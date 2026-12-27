// AutumnXamlTap v9 — Deadlock-free, thread-safe Windows 11 multi-monitor taskbar + native
// Show Hidden Icons (`OverflowRootGrid`) XAML TAP.
// Design goals for 100% Explorer stability on Win11 22H2/23H2/24H2/25H2/26H2:
//   1. Wait for AdviseVisualTreeChange initial tree walk; if NEITHER Taskbar.TaskbarFrame
//      NOR OverflowRootGrid exists on this XAML thread (e.g. Start/Search/Tooltip/Explorer
//      tabs), immediately UnadviseVisualTreeChange (only if Advise succeeded) and detach so
//      unrelated UI threads have ZERO hooks.
//   2. ZERO synchronous `IVisualTreeService` calls inside incoming cross-process `SendMessage`
//      (`InSendMessageEx`) handlers — eliminates `APPLICATION_HANG_XPROC` deadlocks in
//      `Windows.UI.Xaml.dll!Advising::RunOnUIThread`. All mutations run asynchronously on
//      coalesced `WM_TIMER` ticks on Explorer's normal message loop.
//   3. Lock-free shared-memory stats (`Local\AutumnTaskbarTapCfg` / `Local\AutumnOverflowTapCfg`):
//      publishes live packed stats atomically into shared memory so AutumnDeck.exe NEVER needs
//      synchronous cross-process `SendMessageTimeoutW` calls to query TAP state.
//   4. `SRWLOCK`-protected element tracking with handle snapshotting before any `m_vts->*` call,
//      ref-counted `m_msgWnd` lifetime (AddRef on creation, Release on `WM_NCDESTROY`), and zero
//      synchronous disk logging on Explorer's XAML thread.

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objbase.h>
#include <ocidl.h>
#include <oleauto.h>
#include <xamlOM.h>
#include <initguid.h>
#include <stdio.h>
#include <atomic>
#include <unordered_map>
#include <vector>

DEFINE_GUID(CLSID_AutumnXamlTap,
    0x9b4b6b71, 0x3f5d, 0x4b48, 0x9b, 0x72, 0x5c, 0x83, 0x12, 0xa0, 0xf0, 0x04);

#define WM_APP_TAP_APPLY             (WM_USER + 77)
#define WM_APP_TAP_DETACH            (WM_USER + 78)
#define WM_APP_TAP_SCHEDULE          (WM_USER + 79)
#define WM_APP_TAP_VERSION           (WM_USER + 80)
#define WM_APP_TAP_STATS             (WM_USER + 81)
#define WM_APP_TAP_OVERFLOW_APPLY    (WM_USER + 82)
#define WM_APP_TAP_OVERFLOW_STATS    (WM_USER + 83)
#define WM_APP_TAP_OVERFLOW_SCHEDULE (WM_USER + 84)
#define AUTUMN_TAP_PROTO_VER         9

#define TIMER_TAP_COALESCE           1
#define TIMER_TAP_SETTLE             2
#define TIMER_TAP_OV_COALESCE        3
#define TIMER_TAP_OV_SETTLE          4
#define TIMER_TAP_APPLY_DEFERRED     5
#define TIMER_TAP_OV_APPLY_DEFERRED  6
#define TIMER_TAP_DETACH_DEFERRED    7

struct TapSharedConfig {
    UINT32 version;        // 9
    UINT32 active;         // 0 or 1
    UINT32 tint_argb;
    UINT32 border_argb;    // bit 0: 1 = include secondary taskbars, 0 = primary only
    UINT32 stats_pid;      // Explorer PID that owns the slot table
    UINT32 stats_seq;      // monotonic counter bumped on each publish
    UINT32 slot_tid[4];    // XAML UI thread ID owning each AutumnTapMsgWndV9
    UINT32 slot_stats[4];  // PackStats() for each slot
};

struct OverflowTapSharedConfig {
    UINT32 version;        // 2
    UINT32 active;         // 1 = style native overflow, 0 = restore Windows default
    UINT32 mode;           // 1 = transparent (#00000000), 2 = direct XAML tint
    UINT32 bg_argb;        // 0xAARRGGBB
    UINT32 border_argb;    // 0xAARRGGBB
    UINT32 corner_rad;     // DIPs (0 = keep Windows default)
    UINT32 stats_pid;      // Explorer PID
    UINT32 stats_seq;      // monotonic counter bumped on each publish
    UINT32 stats_packed;   // PackOverflowStats()
};

static std::atomic<long> g_dllRefs{ 0 };
static HMODULE g_hMod = nullptr;

struct SrwExGuard {
    SRWLOCK* lock;
    explicit SrwExGuard(SRWLOCK* l) : lock(l) { AcquireSRWLockExclusive(lock); }
    ~SrwExGuard() { ReleaseSRWLockExclusive(lock); }
    SrwExGuard(const SrwExGuard&) = delete;
    SrwExGuard& operator=(const SrwExGuard&) = delete;
};

static bool ContainsHandle(const std::vector<InstanceHandle>& v, InstanceHandle h) {
    for (size_t i = 0; i < v.size(); ++i) {
        if (v[i] == h) return true;
    }
    return false;
}

static void AddUnique(std::vector<InstanceHandle>& v, InstanceHandle h) {
    if (h != 0 && !ContainsHandle(v, h)) {
        v.push_back(h);
    }
}

static void RemoveHandle(std::vector<InstanceHandle>& v, InstanceHandle h) {
    for (size_t i = 0; i < v.size();) {
        if (v[i] == h) {
            v[i] = v.back();
            v.pop_back();
        } else {
            ++i;
        }
    }
}

static bool IsTaskbarFrameType(const wchar_t* name, const wchar_t* typeName) {
    if (typeName && wcsstr(typeName, L"TaskbarFrame") != nullptr) return true;
    if (name && wcscmp(name, L"TaskbarFrame") == 0) return true;
    return false;
}

static bool IsTaskbarBgType(const wchar_t* name, const wchar_t* typeName) {
    if (typeName && wcsstr(typeName, L"TaskbarBackground") != nullptr) return true;
    if (name && wcscmp(name, L"BackgroundControl") == 0) return true;
    return false;
}

static bool IsTaskbarRepeater(const wchar_t* name, const wchar_t* typeName) {
    if (name && wcscmp(name, L"TaskbarFrameRepeater") == 0) return true;
    if (typeName && wcsstr(typeName, L"TaskbarFrameRepeater") != nullptr) return true;
    return false;
}

static bool IsOverflowRootElement(const wchar_t* name, const wchar_t* typeName) {
    if (name && wcscmp(name, L"OverflowRootGrid") == 0) return true;
    if (name && wcscmp(name, L"OverflowFlyoutRoot") == 0) return true;
    if (typeName && wcsstr(typeName, L"NotifyIconOverflow") != nullptr) return true;
    if (typeName && wcsstr(typeName, L"OverflowView") != nullptr) return true;
    return false;
}

static bool IsOverflowBgRectName(const wchar_t* name) {
    if (!name) return false;
    return wcscmp(name, L"BackgroundFill") == 0
        || wcscmp(name, L"BackgroundStroke") == 0
        || wcscmp(name, L"OverflowBackground") == 0
        || wcscmp(name, L"FlyoutBackground") == 0;
}

static void FormatArgbHex(UINT32 argb, wchar_t outBuf[12]) {
    swprintf_s(outBuf, 12, L"#%08X", argb);
}

class AutumnTap final : public IObjectWithSite, public IVisualTreeServiceCallback2 {
    std::atomic<long> m_refs{ 1 };
    SRWLOCK m_lock = SRWLOCK_INIT;
    IVisualTreeService* m_vts = nullptr;
    IUnknown* m_site = nullptr;
    bool m_advised = false;
    HWND m_msgWnd = nullptr;
    DWORD m_msgWndTid = 0;

    // Taskbar Styler state (guarded by m_lock)
    std::vector<InstanceHandle> m_taskbarFrames;
    std::vector<InstanceHandle> m_repeaters;
    std::vector<InstanceHandle> m_bgControls;
    std::vector<InstanceHandle> m_bgContainers;
    std::vector<InstanceHandle> m_edgeRects;
    std::vector<InstanceHandle> m_candidateFillRects;
    std::vector<InstanceHandle> m_candidateStrokeRects;
    std::vector<InstanceHandle> m_hiddenHandles;
    std::vector<InstanceHandle> m_ctrlFallbackHidden;

    // Native Show Hidden Icons Overflow state (guarded by m_lock)
    std::vector<InstanceHandle> m_overflowRoots;
    std::vector<InstanceHandle> m_overflowBgCandidates;
    std::vector<InstanceHandle> m_overflowStyledRoots;
    std::vector<InstanceHandle> m_overflowHiddenRects;

    std::unordered_map<InstanceHandle, InstanceHandle> m_parentMap;

    int m_rectOpacityPropIdx = -1;
    int m_ctrlOpacityPropIdx = -1;
    int m_ovBgPropIdx = -1;
    int m_ovBorderPropIdx = -1;
    int m_ovCornerPropIdx = -1;
    bool m_ovPropsResolved = false;
    bool m_ovUseMicrosoftNs = false;

    std::atomic<bool> m_inTreeInit{ false };
    std::atomic<bool> m_applying{ false };
    std::atomic<UINT32> m_cachedStats{ 0 };
    std::atomic<UINT32> m_cachedOvStats{ 0 };

    TapSharedConfig m_lastCfg{};
    OverflowTapSharedConfig m_ovCfg{};

public:
    AutumnTap() {
        m_lastCfg.version = AUTUMN_TAP_PROTO_VER;
        m_lastCfg.active = 0;
        m_lastCfg.tint_argb = 0;
        m_lastCfg.border_argb = 1;
        m_ovCfg.version = 2;
        m_ovCfg.active = 0;
        m_ovCfg.mode = 1;
        m_ovCfg.corner_rad = 12;
        g_dllRefs.fetch_add(1, std::memory_order_relaxed);
    }

    ~AutumnTap() {
        Shutdown();
        g_dllRefs.fetch_sub(1, std::memory_order_relaxed);
    }

    // IUnknown
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        *ppv = nullptr;
        if (riid == IID_IUnknown || riid == IID_IObjectWithSite) {
            *ppv = static_cast<IObjectWithSite*>(this);
        } else if (riid == __uuidof(IVisualTreeServiceCallback) ||
                   riid == __uuidof(IVisualTreeServiceCallback2)) {
            *ppv = static_cast<IVisualTreeServiceCallback2*>(this);
        } else {
            return E_NOINTERFACE;
        }
        AddRef();
        return S_OK;
    }

    ULONG STDMETHODCALLTYPE AddRef() override {
        return (ULONG)(m_refs.fetch_add(1, std::memory_order_relaxed) + 1);
    }

    ULONG STDMETHODCALLTYPE Release() override {
        long r = m_refs.fetch_sub(1, std::memory_order_acq_rel) - 1;
        if (r == 0) {
            delete this;
            return 0;
        }
        return (ULONG)r;
    }

    // IObjectWithSite
    HRESULT STDMETHODCALLTYPE SetSite(IUnknown* pUnkSite) override {
        Shutdown();
        if (!pUnkSite) {
            return S_OK;
        }

        m_site = pUnkSite;
        m_site->AddRef();

        HRESULT hr = pUnkSite->QueryInterface(__uuidof(IVisualTreeService), (void**)&m_vts);
        if (FAILED(hr) || !m_vts) {
            Shutdown();
            return S_OK;
        }

        m_inTreeInit.store(true, std::memory_order_release);
        hr = m_vts->AdviseVisualTreeChange(this);
        m_inTreeInit.store(false, std::memory_order_release);
        if (SUCCEEDED(hr)) {
            m_advised = true;
        }

        bool hasTargets = false;
        {
            SrwExGuard g(&m_lock);
            hasTargets = !m_taskbarFrames.empty() || !m_overflowRoots.empty();
        }

        // If this XAML dispatcher thread hosts NEITHER Taskbar.TaskbarFrame NOR OverflowRootGrid
        // (e.g. Start menu, Search, hover thumbnails, tooltips, or File Explorer tabs), detach
        // immediately so zero hooks remain active on unrelated UI threads.
        if (FAILED(hr) || !hasTargets) {
            Shutdown();
            return S_OK;
        }

        TapSharedConfig cfg{};
        cfg.version = AUTUMN_TAP_PROTO_VER;
        cfg.border_argb = 1;
        if (ReadSharedConfig(cfg)) {
            SrwExGuard g(&m_lock);
            m_lastCfg.version = cfg.version;
            m_lastCfg.active = cfg.active;
            m_lastCfg.tint_argb = cfg.tint_argb;
            m_lastCfg.border_argb = cfg.border_argb;
        }
        OverflowTapSharedConfig ovCfg{};
        ovCfg.version = 2;
        ovCfg.mode = 1;
        ovCfg.corner_rad = 12;
        if (ReadOverflowSharedConfig(ovCfg)) {
            SrwExGuard g(&m_lock);
            m_ovCfg.version = ovCfg.version;
            m_ovCfg.active = ovCfg.active;
            m_ovCfg.mode = ovCfg.mode;
            m_ovCfg.bg_argb = ovCfg.bg_argb;
            m_ovCfg.border_argb = ovCfg.border_argb;
            m_ovCfg.corner_rad = ovCfg.corner_rad;
        }

        EnsureMsgWnd();
        PublishAllStats();

        HWND msgWnd = m_msgWnd;
        bool wantTaskbar = false;
        UINT32 borderArg = 1;
        bool wantOverflow = false;
        {
            SrwExGuard g(&m_lock);
            wantTaskbar = (m_lastCfg.active != 0 && !m_taskbarFrames.empty());
            borderArg = m_lastCfg.border_argb & 1;
            wantOverflow = (m_ovCfg.active != 0 && !m_overflowRoots.empty());
        }
        if (msgWnd) {
            if (wantTaskbar) {
                PostMessageW(msgWnd, WM_APP_TAP_APPLY, 2, (LPARAM)borderArg);
            }
            if (wantOverflow) {
                PostMessageW(msgWnd, WM_APP_TAP_OVERFLOW_APPLY, 1, 0);
            }
        }
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE GetSite(REFIID riid, void** ppvSite) override {
        if (!ppvSite) return E_POINTER;
        *ppvSite = nullptr;
        if (!m_site) return E_FAIL;
        return m_site->QueryInterface(riid, ppvSite);
    }

    // IVisualTreeServiceCallback
    HRESULT STDMETHODCALLTYPE OnVisualTreeChange(
        ParentChildRelation relation,
        VisualElement element,
        VisualMutationType mutationType) override {
        bool postBg = false;
        bool postOv = false;
        HWND msgWnd = nullptr;

        {
            SrwExGuard g(&m_lock);
            msgWnd = m_msgWnd;
            if (mutationType == Add) {
                if (element.Handle != 0 && relation.Parent != 0) {
                    SetParentLinkLocked(element.Handle, relation.Parent);
                }
                bool addedBg = false;
                bool addedOv = false;

                if (IsOverflowRootElement(element.Name, element.Type)) {
                    AddUnique(m_overflowRoots, element.Handle);
                    addedOv = true;
                }
                if (IsOverflowBgRectName(element.Name)) {
                    AddUnique(m_overflowBgCandidates, element.Handle);
                    if (FindOwnerOverflowRootLocked(element.Handle) != 0) {
                        addedOv = true;
                    }
                }

                if (IsTaskbarFrameType(element.Name, element.Type)) {
                    AddUnique(m_taskbarFrames, element.Handle);
                    addedBg = true;
                } else if (IsTaskbarRepeater(element.Name, element.Type)) {
                    AddUnique(m_repeaters, element.Handle);
                } else if (IsTaskbarBgType(element.Name, element.Type)) {
                    AddUnique(m_bgControls, element.Handle);
                    addedBg = true;
                } else if (element.Name && wcscmp(element.Name, L"ScreenEdgeStroke") == 0) {
                    AddUnique(m_edgeRects, element.Handle);
                    addedBg = true;
                } else if (element.Name && wcscmp(element.Name, L"BackgroundFill") == 0) {
                    AddUnique(m_candidateFillRects, element.Handle);
                    addedBg = true;
                } else if (element.Name && wcscmp(element.Name, L"BackgroundStroke") == 0) {
                    AddUnique(m_candidateStrokeRects, element.Handle);
                    addedBg = true;
                } else if (ContainsHandle(m_bgControls, relation.Parent) ||
                           ContainsHandle(m_bgContainers, relation.Parent)) {
                    if (element.Type && (wcsstr(element.Type, L"Grid") != nullptr ||
                                         wcsstr(element.Type, L"Panel") != nullptr ||
                                         wcsstr(element.Type, L"Border") != nullptr)) {
                        AddUnique(m_bgContainers, element.Handle);
                        addedBg = true;
                    }
                }

                const bool inInit = m_inTreeInit.load(std::memory_order_acquire);
                if (addedBg && !inInit && msgWnd && m_lastCfg.active) {
                    postBg = true;
                }
                if (addedOv && !inInit && msgWnd && m_ovCfg.active) {
                    postOv = true;
                }
            } else if (mutationType == Remove) {
                RemoveHandle(m_taskbarFrames, element.Handle);
                RemoveHandle(m_repeaters, element.Handle);
                RemoveHandle(m_bgControls, element.Handle);
                RemoveHandle(m_bgContainers, element.Handle);
                RemoveHandle(m_edgeRects, element.Handle);
                RemoveHandle(m_candidateFillRects, element.Handle);
                RemoveHandle(m_candidateStrokeRects, element.Handle);
                RemoveHandle(m_hiddenHandles, element.Handle);
                RemoveHandle(m_ctrlFallbackHidden, element.Handle);
                RemoveHandle(m_overflowRoots, element.Handle);
                RemoveHandle(m_overflowBgCandidates, element.Handle);
                RemoveHandle(m_overflowStyledRoots, element.Handle);
                RemoveHandle(m_overflowHiddenRects, element.Handle);
                m_parentMap.erase(element.Handle);
            }
        }

        if (postBg && msgWnd) {
            PostMessageW(msgWnd, WM_APP_TAP_SCHEDULE, 0, 0);
        }
        if (postOv && msgWnd) {
            PostMessageW(msgWnd, WM_APP_TAP_OVERFLOW_SCHEDULE, 0, 0);
        }
        return S_OK;
    }

    // IVisualTreeServiceCallback2
    HRESULT STDMETHODCALLTYPE OnElementStateChanged(
        InstanceHandle element,
        VisualElementState /*elementState*/,
        LPCWSTR /*context*/) override {
        if (m_applying.load(std::memory_order_acquire)) {
            return S_OK;
        }
        bool postBg = false;
        bool postOv = false;
        HWND msgWnd = nullptr;
        {
            SrwExGuard g(&m_lock);
            msgWnd = m_msgWnd;
            if (!msgWnd) return S_OK;
            if (m_lastCfg.active) {
                const bool isRect = ContainsHandle(m_edgeRects, element) ||
                                    ContainsHandle(m_candidateFillRects, element) ||
                                    ContainsHandle(m_candidateStrokeRects, element);
                const bool isContainer = ContainsHandle(m_bgControls, element) ||
                                         ContainsHandle(m_taskbarFrames, element);
                if (isRect) {
                    RemoveHandle(m_hiddenHandles, element);
                    postBg = true;
                } else if (isContainer) {
                    m_hiddenHandles.clear();
                    postBg = true;
                }
            }
            if (m_ovCfg.active) {
                const bool isOvRoot = ContainsHandle(m_overflowRoots, element);
                const bool isOvRect = ContainsHandle(m_overflowBgCandidates, element) &&
                                      FindOwnerOverflowRootLocked(element) != 0;
                if (isOvRoot || isOvRect) {
                    RemoveHandle(m_overflowStyledRoots, element);
                    RemoveHandle(m_overflowHiddenRects, element);
                    postOv = true;
                }
            }
        }
        if (postBg && msgWnd) {
            PostMessageW(msgWnd, WM_APP_TAP_SCHEDULE, 0, 0);
        }
        if (postOv && msgWnd) {
            PostMessageW(msgWnd, WM_APP_TAP_OVERFLOW_SCHEDULE, 0, 0);
        }
        return S_OK;
    }

private:
    void SetParentLinkLocked(InstanceHandle child, InstanceHandle parent) {
        auto it = m_parentMap.find(child);
        if (it != m_parentMap.end()) {
            it->second = parent;
            return;
        }
        if (m_parentMap.size() < 24576) {
            m_parentMap.emplace(child, parent);
        }
    }

    InstanceHandle FindParentLocked(InstanceHandle child) const {
        auto it = m_parentMap.find(child);
        return (it != m_parentMap.end()) ? it->second : 0;
    }

    InstanceHandle FindOwnerTaskbarFrameLocked(InstanceHandle h) const {
        InstanceHandle cur = h;
        for (int depth = 0; depth < 20 && cur != 0; ++depth) {
            if (ContainsHandle(m_taskbarFrames, cur)) {
                return cur;
            }
            cur = FindParentLocked(cur);
        }
        return 0;
    }

    InstanceHandle FindOwnerBgControlLocked(InstanceHandle h) const {
        InstanceHandle cur = h;
        for (int depth = 0; depth < 16 && cur != 0; ++depth) {
            if (ContainsHandle(m_bgControls, cur)) {
                return cur;
            }
            cur = FindParentLocked(cur);
        }
        return 0;
    }

    InstanceHandle FindOwnerOverflowRootLocked(InstanceHandle h) const {
        InstanceHandle cur = h;
        for (int depth = 0; depth < 16 && cur != 0; ++depth) {
            if (ContainsHandle(m_overflowRoots, cur)) {
                return cur;
            }
            cur = FindParentLocked(cur);
        }
        return 0;
    }

    bool IsScopedTaskbarBgRectLocked(InstanceHandle h) const {
        if (FindOwnerOverflowRootLocked(h) != 0) return false;
        return FindOwnerBgControlLocked(h) != 0 || FindOwnerTaskbarFrameLocked(h) != 0;
    }

    bool ShouldHideElementLocked(InstanceHandle h, bool active, bool includeSecondary) const {
        if (!active) return false;
        if (includeSecondary || m_taskbarFrames.size() <= 1) return true;
        InstanceHandle owner = FindOwnerTaskbarFrameLocked(h);
        if (owner == 0) return true;
        return owner == m_taskbarFrames[0];
    }

    UINT32 PackStatsLocked() const {
        UINT32 frames = (UINT32)(m_taskbarFrames.size() > 255 ? 255 : m_taskbarFrames.size());
        UINT32 ctrls = (UINT32)(m_bgControls.size() > 255 ? 255 : m_bgControls.size());
        size_t resolvedRects = m_edgeRects.size();
        for (size_t i = 0; i < m_candidateFillRects.size(); ++i) {
            if (IsScopedTaskbarBgRectLocked(m_candidateFillRects[i])) resolvedRects++;
        }
        for (size_t i = 0; i < m_candidateStrokeRects.size(); ++i) {
            if (IsScopedTaskbarBgRectLocked(m_candidateStrokeRects[i])) resolvedRects++;
        }
        UINT32 rects = (UINT32)(resolvedRects > 255 ? 255 : resolvedRects);
        UINT32 hidden = (UINT32)(m_hiddenHandles.size() > 127 ? 127 : m_hiddenHandles.size());
        UINT32 repBit = m_repeaters.empty() ? 0u : 0x80000000u;
        return repBit | (hidden << 24) | (rects << 16) | (ctrls << 8) | frames;
    }

    UINT32 PackOverflowStatsLocked() const {
        UINT32 roots = (UINT32)(m_overflowRoots.size() > 255 ? 255 : m_overflowRoots.size());
        size_t styledTotal = m_overflowStyledRoots.size() + m_overflowHiddenRects.size();
        UINT32 styled = (UINT32)(styledTotal > 255 ? 255 : styledTotal);
        UINT32 activeBit = (m_ovCfg.active != 0) ? 0x80000000u : 0u;
        return activeBit | (styled << 16) | roots;
    }

    void PublishTaskbarStatsToShm(UINT32 packed) {
        m_cachedStats.store(packed, std::memory_order_release);
        HANDLE hMap = OpenFileMappingW(FILE_MAP_WRITE | FILE_MAP_READ, FALSE, L"Local\\AutumnTaskbarTapCfg");
        if (!hMap) return;
        auto* cfg = (TapSharedConfig*)MapViewOfFile(hMap, FILE_MAP_WRITE | FILE_MAP_READ, 0, 0, sizeof(TapSharedConfig));
        if (cfg) {
            const DWORD pid = GetCurrentProcessId();
            const DWORD tid = m_msgWndTid ? m_msgWndTid : GetCurrentThreadId();
            LONG prevPid = InterlockedCompareExchange((volatile LONG*)&cfg->stats_pid, (LONG)pid, (LONG)pid);
            if ((DWORD)prevPid != pid) {
                InterlockedExchange((volatile LONG*)&cfg->stats_pid, (LONG)pid);
                for (int i = 0; i < 4; ++i) {
                    InterlockedExchange((volatile LONG*)&cfg->slot_tid[i], 0);
                    InterlockedExchange((volatile LONG*)&cfg->slot_stats[i], 0);
                }
            }
            int slot = -1;
            for (int i = 0; i < 4; ++i) {
                if ((DWORD)cfg->slot_tid[i] == tid) {
                    slot = i;
                    break;
                }
            }
            if (slot < 0) {
                for (int i = 0; i < 4; ++i) {
                    if (InterlockedCompareExchange((volatile LONG*)&cfg->slot_tid[i], (LONG)tid, 0) == 0) {
                        slot = i;
                        break;
                    }
                }
            }
            if (slot < 0) slot = 0;
            InterlockedExchange((volatile LONG*)&cfg->slot_stats[slot], (LONG)packed);
            InterlockedIncrement((volatile LONG*)&cfg->stats_seq);
            UnmapViewOfFile(cfg);
        }
        CloseHandle(hMap);
    }

    void PublishOverflowStatsToShm(UINT32 packed) {
        m_cachedOvStats.store(packed, std::memory_order_release);
        HANDLE hMap = OpenFileMappingW(FILE_MAP_WRITE | FILE_MAP_READ, FALSE, L"Local\\AutumnOverflowTapCfg");
        if (!hMap) return;
        auto* cfg = (OverflowTapSharedConfig*)MapViewOfFile(hMap, FILE_MAP_WRITE | FILE_MAP_READ, 0, 0, sizeof(OverflowTapSharedConfig));
        if (cfg) {
            InterlockedExchange((volatile LONG*)&cfg->stats_pid, (LONG)GetCurrentProcessId());
            InterlockedExchange((volatile LONG*)&cfg->stats_packed, (LONG)packed);
            InterlockedIncrement((volatile LONG*)&cfg->stats_seq);
            UnmapViewOfFile(cfg);
        }
        CloseHandle(hMap);
    }

    void PublishAllStats() {
        UINT32 tb = 0;
        UINT32 ov = 0;
        {
            SrwExGuard g(&m_lock);
            tb = PackStatsLocked();
            ov = PackOverflowStatsLocked();
        }
        PublishTaskbarStatsToShm(tb);
        PublishOverflowStatsToShm(ov);
    }

    static bool ReadSharedConfig(TapSharedConfig& outCfg) {
        HANDLE hMap = OpenFileMappingW(FILE_MAP_READ, FALSE, L"Local\\AutumnTaskbarTapCfg");
        if (!hMap) return false;
        // Map only the 16-byte header so both legacy and v9 mappings succeed safely.
        const void* view = MapViewOfFile(hMap, FILE_MAP_READ, 0, 0, 16);
        bool ok = false;
        if (view) {
            const UINT32* hdr = (const UINT32*)view;
            outCfg.version = hdr[0];
            outCfg.active = hdr[1];
            outCfg.tint_argb = hdr[2];
            outCfg.border_argb = hdr[3];
            UnmapViewOfFile(view);
            ok = true;
        }
        CloseHandle(hMap);
        return ok;
    }

    static bool ReadOverflowSharedConfig(OverflowTapSharedConfig& outCfg) {
        HANDLE hMap = OpenFileMappingW(FILE_MAP_READ, FALSE, L"Local\\AutumnOverflowTapCfg");
        if (!hMap) return false;
        const void* view = MapViewOfFile(hMap, FILE_MAP_READ, 0, 0, 24);
        bool ok = false;
        if (view) {
            const UINT32* hdr = (const UINT32*)view;
            outCfg.version = hdr[0];
            outCfg.active = hdr[1];
            outCfg.mode = hdr[2];
            outCfg.bg_argb = hdr[3];
            outCfg.border_argb = hdr[4];
            outCfg.corner_rad = hdr[5];
            UnmapViewOfFile(view);
            ok = true;
        }
        CloseHandle(hMap);
        return ok;
    }

    void EnsureMsgWnd() {
        if (m_msgWnd) return;
        WNDCLASSEXW wc{};
        wc.cbSize = sizeof(wc);
        wc.lpfnWndProc = MsgWndProc;
        wc.hInstance = g_hMod ? g_hMod : GetModuleHandleW(nullptr);
        wc.lpszClassName = L"AutumnTapMsgWndV9";
        RegisterClassExW(&wc);
        // Hold an extra COM ref for the lifetime of the message window (released in WM_NCDESTROY)
        // so MsgWndProc can NEVER dereference a freed AutumnTap during asynchronous shutdown.
        AddRef();
        HWND hw = CreateWindowExW(
            0, L"AutumnTapMsgWndV9", L"AutumnTapCtrlV9",
            0, 0, 0, 0, 0, HWND_MESSAGE, nullptr, wc.hInstance, this);
        if (hw) {
            SrwExGuard g(&m_lock);
            m_msgWnd = hw;
            m_msgWndTid = GetCurrentThreadId();
        } else {
            Release();
        }
    }

    void Shutdown() {
        HWND msgWnd = nullptr;
        DWORD msgTid = 0;
        IVisualTreeService* vts = nullptr;
        IUnknown* site = nullptr;
        bool advised = false;
        {
            SrwExGuard g(&m_lock);
            msgWnd = m_msgWnd;
            msgTid = m_msgWndTid;
            m_msgWnd = nullptr;
            m_msgWndTid = 0;
            vts = m_vts;
            m_vts = nullptr;
            advised = m_advised;
            m_advised = false;
            site = m_site;
            m_site = nullptr;
            m_taskbarFrames.clear();
            m_repeaters.clear();
            m_bgControls.clear();
            m_bgContainers.clear();
            m_edgeRects.clear();
            m_candidateFillRects.clear();
            m_candidateStrokeRects.clear();
            m_hiddenHandles.clear();
            m_ctrlFallbackHidden.clear();
            m_overflowRoots.clear();
            m_overflowBgCandidates.clear();
            m_overflowStyledRoots.clear();
            m_overflowHiddenRects.clear();
            m_parentMap.clear();
            m_rectOpacityPropIdx = -1;
            m_ctrlOpacityPropIdx = -1;
            m_ovBgPropIdx = -1;
            m_ovBorderPropIdx = -1;
            m_ovCornerPropIdx = -1;
            m_ovPropsResolved = false;
            m_ovUseMicrosoftNs = false;
        }
        if (msgWnd && IsWindow(msgWnd)) {
            KillTimer(msgWnd, TIMER_TAP_COALESCE);
            KillTimer(msgWnd, TIMER_TAP_SETTLE);
            KillTimer(msgWnd, TIMER_TAP_OV_COALESCE);
            KillTimer(msgWnd, TIMER_TAP_OV_SETTLE);
            KillTimer(msgWnd, TIMER_TAP_APPLY_DEFERRED);
            KillTimer(msgWnd, TIMER_TAP_OV_APPLY_DEFERRED);
            KillTimer(msgWnd, TIMER_TAP_DETACH_DEFERRED);
            if (GetCurrentThreadId() == msgTid) {
                DestroyWindow(msgWnd);
            } else {
                PostMessageW(msgWnd, WM_CLOSE, 0, 0);
            }
        }
        if (vts) {
            if (advised) {
                vts->UnadviseVisualTreeChange(this);
            }
            vts->Release();
        }
        if (site) {
            site->Release();
        }
    }

    static LRESULT CALLBACK MsgWndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
        if (msg == WM_NCCREATE) {
            auto* cs = (const CREATESTRUCTW*)lp;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (LONG_PTR)cs->lpCreateParams);
            return TRUE;
        }
        auto* self = (AutumnTap*)GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if (msg == WM_CLOSE) {
            DestroyWindow(hwnd);
            return 0;
        }
        if (msg == WM_NCDESTROY) {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            if (self) {
                self->Release();
            }
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        if (!self) return DefWindowProcW(hwnd, msg, wp, lp);

        // Lock-free instant replies: NEVER call IVisualTreeService inside SendMessage!
        if (msg == WM_APP_TAP_VERSION) {
            return AUTUMN_TAP_PROTO_VER;
        }
        if (msg == WM_APP_TAP_STATS) {
            return (LRESULT)(ULONG_PTR)self->m_cachedStats.load(std::memory_order_acquire);
        }
        if (msg == WM_APP_TAP_OVERFLOW_STATS) {
            return (LRESULT)(ULONG_PTR)self->m_cachedOvStats.load(std::memory_order_acquire);
        }

        // All XAML mutation messages update desired config immediately and defer actual
        // `IVisualTreeService` calls to a 1ms WM_TIMER tick on Explorer's message pump.
        // This guarantees `Windows.UI.Xaml.dll!Advising::RunOnUIThread` is NEVER invoked
        // inside an input-synchronous cross-process SendMessage!
        if (msg == WM_APP_TAP_APPLY) {
            KillTimer(hwnd, TIMER_TAP_COALESCE);
            KillTimer(hwnd, TIMER_TAP_SETTLE);
            TapSharedConfig cfg{};
            {
                SrwExGuard g(&self->m_lock);
                cfg = self->m_lastCfg;
            }
            if (wp == 1) {
                ReadSharedConfig(cfg);
                cfg.active = 1;
                cfg.border_argb = (UINT32)(lp & 1);
            } else if (wp == 2) {
                if (!ReadSharedConfig(cfg)) {
                    cfg.active = 0;
                    cfg.border_argb = (UINT32)(lp & 1);
                }
            } else {
                cfg.active = 0;
                cfg.border_argb = 1;
            }
            {
                SrwExGuard g(&self->m_lock);
                self->m_hiddenHandles.clear();
                self->m_lastCfg.version = cfg.version;
                self->m_lastCfg.active = cfg.active;
                self->m_lastCfg.tint_argb = cfg.tint_argb;
                self->m_lastCfg.border_argb = cfg.border_argb;
            }
            SetTimer(hwnd, TIMER_TAP_APPLY_DEFERRED, 1, nullptr);
            return (LRESULT)(ULONG_PTR)self->m_cachedStats.load(std::memory_order_acquire);
        }
        if (msg == WM_APP_TAP_OVERFLOW_APPLY) {
            KillTimer(hwnd, TIMER_TAP_OV_COALESCE);
            KillTimer(hwnd, TIMER_TAP_OV_SETTLE);
            OverflowTapSharedConfig ovCfg{};
            {
                SrwExGuard g(&self->m_lock);
                ovCfg = self->m_ovCfg;
            }
            if (wp != 0) {
                ReadOverflowSharedConfig(ovCfg);
                ovCfg.active = 1;
            } else {
                ovCfg.active = 0;
            }
            {
                SrwExGuard g(&self->m_lock);
                self->m_ovCfg.version = ovCfg.version;
                self->m_ovCfg.active = ovCfg.active;
                self->m_ovCfg.mode = ovCfg.mode;
                self->m_ovCfg.bg_argb = ovCfg.bg_argb;
                self->m_ovCfg.border_argb = ovCfg.border_argb;
                self->m_ovCfg.corner_rad = ovCfg.corner_rad;
                if (ovCfg.active != 0) {
                    self->m_overflowStyledRoots.clear();
                    self->m_overflowHiddenRects.clear();
                }
            }
            SetTimer(hwnd, TIMER_TAP_OV_APPLY_DEFERRED, 1, nullptr);
            return (LRESULT)(ULONG_PTR)self->m_cachedOvStats.load(std::memory_order_acquire);
        }
        if (msg == WM_APP_TAP_SCHEDULE) {
            SetTimer(hwnd, TIMER_TAP_COALESCE, 90, nullptr);
            return 1;
        }
        if (msg == WM_APP_TAP_OVERFLOW_SCHEDULE) {
            SetTimer(hwnd, TIMER_TAP_OV_COALESCE, 16, nullptr);
            return 1;
        }
        if (msg == WM_APP_TAP_DETACH) {
            KillTimer(hwnd, TIMER_TAP_COALESCE);
            KillTimer(hwnd, TIMER_TAP_SETTLE);
            KillTimer(hwnd, TIMER_TAP_OV_COALESCE);
            KillTimer(hwnd, TIMER_TAP_OV_SETTLE);
            KillTimer(hwnd, TIMER_TAP_APPLY_DEFERRED);
            KillTimer(hwnd, TIMER_TAP_OV_APPLY_DEFERRED);
            {
                SrwExGuard g(&self->m_lock);
                self->m_lastCfg.active = 0;
                self->m_hiddenHandles.clear();
                self->m_ovCfg.active = 0;
            }
            SetTimer(hwnd, TIMER_TAP_DETACH_DEFERRED, 1, nullptr);
            return 1;
        }
        if (msg == WM_TIMER) {
            if (wp == TIMER_TAP_APPLY_DEFERRED) {
                KillTimer(hwnd, wp);
                bool active = false;
                bool includeSec = true;
                {
                    SrwExGuard g(&self->m_lock);
                    active = (self->m_lastCfg.active != 0);
                    includeSec = ((self->m_lastCfg.border_argb & 1) != 0);
                }
                self->ApplyOpacityToBgTargets(active, includeSec);
                self->PublishAllStats();
                if (active) {
                    SetTimer(hwnd, TIMER_TAP_SETTLE, 260, nullptr);
                }
                return 0;
            }
            if (wp == TIMER_TAP_COALESCE || wp == TIMER_TAP_SETTLE) {
                KillTimer(hwnd, wp);
                bool active = false;
                bool includeSec = true;
                {
                    SrwExGuard g(&self->m_lock);
                    active = (self->m_lastCfg.active != 0);
                    includeSec = ((self->m_lastCfg.border_argb & 1) != 0);
                    if (active && wp == TIMER_TAP_SETTLE) {
                        self->m_hiddenHandles.clear();
                    }
                }
                if (active) {
                    self->ApplyOpacityToBgTargets(true, includeSec);
                    self->PublishAllStats();
                }
                return 0;
            }
            if (wp == TIMER_TAP_OV_APPLY_DEFERRED) {
                KillTimer(hwnd, wp);
                OverflowTapSharedConfig ovCfg{};
                {
                    SrwExGuard g(&self->m_lock);
                    ovCfg = self->m_ovCfg;
                }
                self->ApplyOverflowStyle(ovCfg);
                self->PublishAllStats();
                if (ovCfg.active != 0) {
                    SetTimer(hwnd, TIMER_TAP_OV_SETTLE, 140, nullptr);
                }
                return 0;
            }
            if (wp == TIMER_TAP_OV_COALESCE || wp == TIMER_TAP_OV_SETTLE) {
                KillTimer(hwnd, wp);
                OverflowTapSharedConfig ovCfg{};
                {
                    SrwExGuard g(&self->m_lock);
                    ovCfg = self->m_ovCfg;
                    if (ovCfg.active != 0 && wp == TIMER_TAP_OV_SETTLE) {
                        self->m_overflowStyledRoots.clear();
                        self->m_overflowHiddenRects.clear();
                    }
                }
                if (ovCfg.active != 0) {
                    self->ApplyOverflowStyle(ovCfg);
                    self->PublishAllStats();
                }
                return 0;
            }
            if (wp == TIMER_TAP_DETACH_DEFERRED) {
                KillTimer(hwnd, wp);
                OverflowTapSharedConfig ovCfg{};
                {
                    SrwExGuard g(&self->m_lock);
                    ovCfg = self->m_ovCfg;
                    ovCfg.active = 0;
                }
                self->ApplyOpacityToBgTargets(false, true);
                self->ApplyOverflowStyle(ovCfg);
                self->PublishAllStats();
                return 0;
            }
        }
        return DefWindowProcW(hwnd, msg, wp, lp);
    }

    int ResolveOpacityPropIndex(IVisualTreeService* vts, InstanceHandle handle, int& cacheSlot) {
        if (cacheSlot >= 0) return cacheSlot;
        if (!vts) return -1;
        unsigned int srcCount = 0, propCount = 0;
        PropertyChainSource* sources = nullptr;
        PropertyChainValue* props = nullptr;
        if (FAILED(vts->GetPropertyValuesChain(handle, &srcCount, &sources, &propCount, &props))) {
            return -1;
        }
        int found = -1;
        for (unsigned int i = 0; i < propCount; ++i) {
            if (found < 0 && props[i].PropertyName && wcscmp(props[i].PropertyName, L"Opacity") == 0) {
                found = (int)props[i].Index;
            }
            SysFreeString(props[i].Type);
            SysFreeString(props[i].DeclaringType);
            SysFreeString(props[i].ValueType);
            SysFreeString(props[i].ItemType);
            SysFreeString(props[i].Value);
            SysFreeString(props[i].PropertyName);
        }
        for (unsigned int i = 0; i < srcCount; ++i) {
            SysFreeString(sources[i].TargetType);
            SysFreeString(sources[i].Name);
            SysFreeString(sources[i].SrcInfo.FileName);
            SysFreeString(sources[i].SrcInfo.Hash);
        }
        if (sources) CoTaskMemFree(sources);
        if (props) CoTaskMemFree(props);
        if (found >= 0) {
            cacheSlot = found;
        }
        return found;
    }

    void ResolveOverflowPropIndices(IVisualTreeService* vts, InstanceHandle handle) {
        if (m_ovPropsResolved || !vts) return;
        unsigned int srcCount = 0, propCount = 0;
        PropertyChainSource* sources = nullptr;
        PropertyChainValue* props = nullptr;
        if (FAILED(vts->GetPropertyValuesChain(handle, &srcCount, &sources, &propCount, &props))) {
            return;
        }
        for (unsigned int i = 0; i < propCount; ++i) {
            if (props[i].PropertyName) {
                if (m_ovBgPropIdx < 0 && wcscmp(props[i].PropertyName, L"Background") == 0) {
                    m_ovBgPropIdx = (int)props[i].Index;
                    if (props[i].DeclaringType && wcsstr(props[i].DeclaringType, L"Microsoft.UI.Xaml.") != nullptr) {
                        m_ovUseMicrosoftNs = true;
                    }
                } else if (m_ovBorderPropIdx < 0 && wcscmp(props[i].PropertyName, L"BorderBrush") == 0) {
                    m_ovBorderPropIdx = (int)props[i].Index;
                } else if (m_ovCornerPropIdx < 0 && wcscmp(props[i].PropertyName, L"CornerRadius") == 0) {
                    m_ovCornerPropIdx = (int)props[i].Index;
                }
            }
            SysFreeString(props[i].Type);
            SysFreeString(props[i].DeclaringType);
            SysFreeString(props[i].ValueType);
            SysFreeString(props[i].ItemType);
            SysFreeString(props[i].Value);
            SysFreeString(props[i].PropertyName);
        }
        for (unsigned int i = 0; i < srcCount; ++i) {
            SysFreeString(sources[i].TargetType);
            SysFreeString(sources[i].Name);
            SysFreeString(sources[i].SrcInfo.FileName);
            SysFreeString(sources[i].SrcInfo.Hash);
        }
        if (sources) CoTaskMemFree(sources);
        if (props) CoTaskMemFree(props);
        if (m_ovBgPropIdx >= 0 || m_ovBorderPropIdx >= 0) {
            m_ovPropsResolved = true;
        }
    }

    bool CreateXamlInstanceDualNs(
        IVisualTreeService* vts,
        const wchar_t* relTypeName,
        const wchar_t* valueStr,
        InstanceHandle* outInst) {
        if (!vts || !outInst) return false;
        *outInst = 0;
        wchar_t primary[128];
        wchar_t secondary[128];
        swprintf_s(
            primary, 128, L"%s.%s",
            m_ovUseMicrosoftNs ? L"Microsoft.UI.Xaml" : L"Windows.UI.Xaml",
            relTypeName);
        swprintf_s(
            secondary, 128, L"%s.%s",
            m_ovUseMicrosoftNs ? L"Windows.UI.Xaml" : L"Microsoft.UI.Xaml",
            relTypeName);
        BSTR bVal = SysAllocString(valueStr);
        if (!bVal) return false;
        bool ok = false;
        for (int pass = 0; pass < 2 && !ok; ++pass) {
            BSTR bType = SysAllocString(pass == 0 ? primary : secondary);
            if (!bType) continue;
            InstanceHandle inst = 0;
            if (SUCCEEDED(vts->CreateInstance(bType, bVal, &inst)) && inst != 0) {
                *outInst = inst;
                ok = true;
            }
            SysFreeString(bType);
        }
        SysFreeString(bVal);
        return ok;
    }

    bool SetHandleOpacity(
        IVisualTreeService* vts,
        InstanceHandle h,
        int& propCache,
        bool wantHide,
        BSTR bstrType,
        BSTR bstrZero,
        BSTR bstrOne,
        std::vector<InstanceHandle>& hiddenVec) {
        {
            SrwExGuard g(&m_lock);
            if (wantHide && ContainsHandle(hiddenVec, h)) {
                return true;
            }
        }
        int idx = ResolveOpacityPropIndex(vts, h, propCache);
        if (idx < 0) return false;
        InstanceHandle valInst = 0;
        if (SUCCEEDED(vts->CreateInstance(bstrType, wantHide ? bstrZero : bstrOne, &valInst)) && valInst) {
            if (SUCCEEDED(vts->SetProperty(h, valInst, (unsigned int)idx))) {
                SrwExGuard g(&m_lock);
                if (wantHide) {
                    AddUnique(hiddenVec, h);
                } else {
                    RemoveHandle(hiddenVec, h);
                }
                return true;
            }
        }
        return false;
    }

    void ApplyOverflowStyle(const OverflowTapSharedConfig& cfg) {
        if (m_applying.exchange(true, std::memory_order_acq_rel)) return;
        IVisualTreeService* vts = nullptr;
        std::vector<InstanceHandle> roots;
        std::vector<InstanceHandle> styledRoots;
        std::vector<InstanceHandle> cands;
        std::vector<InstanceHandle> prevRects;
        {
            SrwExGuard g(&m_lock);
            if (!m_vts || (m_overflowRoots.empty() && m_overflowStyledRoots.empty() && m_overflowHiddenRects.empty())) {
                m_applying.store(false, std::memory_order_release);
                return;
            }
            vts = m_vts;
            vts->AddRef();
            roots = m_overflowRoots;
            styledRoots = m_overflowStyledRoots;
            for (size_t i = 0; i < m_overflowBgCandidates.size(); ++i) {
                if (FindOwnerOverflowRootLocked(m_overflowBgCandidates[i]) != 0) {
                    AddUnique(cands, m_overflowBgCandidates[i]);
                }
            }
            prevRects = m_overflowHiddenRects;
        }

        const bool active = cfg.active != 0;
        if (active) {
            UINT32 targetBg = (cfg.mode == 1) ? 0x00000000u : cfg.bg_argb;
            UINT32 targetBorder = (cfg.mode == 1) ? 0x00000000u : cfg.border_argb;
            wchar_t bgHex[12];
            wchar_t borderHex[12];
            FormatArgbHex(targetBg, bgHex);
            FormatArgbHex(targetBorder, borderHex);

            for (size_t i = 0; i < roots.size(); ++i) {
                InstanceHandle h = roots[i];
                if (ContainsHandle(styledRoots, h)) continue;
                ResolveOverflowPropIndices(vts, h);
                bool anyStyled = false;
                if (m_ovBgPropIdx >= 0) {
                    InstanceHandle brInst = 0;
                    if (CreateXamlInstanceDualNs(vts, L"Media.SolidColorBrush", bgHex, &brInst)) {
                        if (SUCCEEDED(vts->SetProperty(h, brInst, (unsigned int)m_ovBgPropIdx))) {
                            anyStyled = true;
                        }
                    }
                }
                if (m_ovBorderPropIdx >= 0) {
                    InstanceHandle brInst = 0;
                    if (CreateXamlInstanceDualNs(vts, L"Media.SolidColorBrush", borderHex, &brInst)) {
                        if (SUCCEEDED(vts->SetProperty(h, brInst, (unsigned int)m_ovBorderPropIdx))) {
                            anyStyled = true;
                        }
                    }
                }
                if (cfg.corner_rad > 0 && m_ovCornerPropIdx >= 0) {
                    wchar_t crBuf[16];
                    swprintf_s(crBuf, 16, L"%u", cfg.corner_rad > 24 ? 24u : cfg.corner_rad);
                    InstanceHandle crInst = 0;
                    if (CreateXamlInstanceDualNs(vts, L"CornerRadius", crBuf, &crInst)) {
                        vts->SetProperty(h, crInst, (unsigned int)m_ovCornerPropIdx);
                    }
                }
                if (anyStyled) {
                    SrwExGuard g(&m_lock);
                    AddUnique(m_overflowStyledRoots, h);
                }
            }

            BSTR bstrType = SysAllocString(L"Windows.Foundation.Double");
            BSTR bstrZero = SysAllocString(L"0");
            BSTR bstrOne = SysAllocString(L"1");
            if (bstrType && bstrZero && bstrOne) {
                for (size_t i = 0; i < cands.size(); ++i) {
                    SetHandleOpacity(
                        vts, cands[i], m_rectOpacityPropIdx, true, bstrType, bstrZero, bstrOne, m_overflowHiddenRects);
                }
            }
            if (bstrType) SysFreeString(bstrType);
            if (bstrZero) SysFreeString(bstrZero);
            if (bstrOne) SysFreeString(bstrOne);
        } else {
            std::vector<InstanceHandle> toRestore = styledRoots;
            for (size_t i = 0; i < roots.size(); ++i) {
                AddUnique(toRestore, roots[i]);
            }
            for (size_t i = 0; i < toRestore.size(); ++i) {
                InstanceHandle h = toRestore[i];
                if (m_ovBgPropIdx >= 0) {
                    vts->ClearProperty(h, (unsigned int)m_ovBgPropIdx);
                }
                if (m_ovBorderPropIdx >= 0) {
                    vts->ClearProperty(h, (unsigned int)m_ovBorderPropIdx);
                }
                if (m_ovCornerPropIdx >= 0) {
                    vts->ClearProperty(h, (unsigned int)m_ovCornerPropIdx);
                }
            }
            {
                SrwExGuard g(&m_lock);
                m_overflowStyledRoots.clear();
            }

            if (!prevRects.empty()) {
                BSTR bstrType = SysAllocString(L"Windows.Foundation.Double");
                BSTR bstrZero = SysAllocString(L"0");
                BSTR bstrOne = SysAllocString(L"1");
                if (bstrType && bstrZero && bstrOne) {
                    for (size_t i = 0; i < prevRects.size(); ++i) {
                        SetHandleOpacity(
                            vts, prevRects[i], m_rectOpacityPropIdx, false, bstrType, bstrZero, bstrOne, m_overflowHiddenRects);
                    }
                }
                if (bstrType) SysFreeString(bstrType);
                if (bstrZero) SysFreeString(bstrZero);
                if (bstrOne) SysFreeString(bstrOne);
                SrwExGuard g(&m_lock);
                m_overflowHiddenRects.clear();
            }
        }
        vts->Release();
        m_applying.store(false, std::memory_order_release);
    }

    void ApplyOpacityToBgTargets(bool active, bool includeSecondary) {
        if (m_applying.exchange(true, std::memory_order_acq_rel)) return;

        IVisualTreeService* vts = nullptr;
        std::vector<std::pair<InstanceHandle, bool>> rectWork;
        std::vector<std::pair<InstanceHandle, bool>> ctrlWork;
        std::vector<InstanceHandle> prevFallbackToRestore;

        {
            SrwExGuard g(&m_lock);
            if (!m_vts) {
                m_applying.store(false, std::memory_order_release);
                return;
            }
            std::vector<InstanceHandle> rects;
            rects.reserve(m_edgeRects.size() + m_candidateFillRects.size() + m_candidateStrokeRects.size());
            for (size_t i = 0; i < m_edgeRects.size(); ++i) {
                AddUnique(rects, m_edgeRects[i]);
            }
            std::vector<InstanceHandle> bgCtrlsWithFill;
            for (size_t i = 0; i < m_candidateFillRects.size(); ++i) {
                InstanceHandle h = m_candidateFillRects[i];
                if (FindOwnerOverflowRootLocked(h) != 0) continue;
                InstanceHandle ownerCtrl = FindOwnerBgControlLocked(h);
                if (ownerCtrl != 0) {
                    AddUnique(bgCtrlsWithFill, ownerCtrl);
                    AddUnique(rects, h);
                } else if (FindOwnerTaskbarFrameLocked(h) != 0) {
                    AddUnique(rects, h);
                }
            }
            for (size_t i = 0; i < m_candidateStrokeRects.size(); ++i) {
                InstanceHandle h = m_candidateStrokeRects[i];
                if (IsScopedTaskbarBgRectLocked(h)) {
                    AddUnique(rects, h);
                }
            }
            if (rects.empty() && m_bgControls.empty() && m_ctrlFallbackHidden.empty()) {
                m_applying.store(false, std::memory_order_release);
                return;
            }
            vts = m_vts;
            vts->AddRef();

            rectWork.reserve(rects.size());
            for (size_t i = 0; i < rects.size(); ++i) {
                InstanceHandle h = rects[i];
                rectWork.push_back({ h, ShouldHideElementLocked(h, active, includeSecondary) });
            }
            ctrlWork.reserve(m_bgControls.size());
            for (size_t i = 0; i < m_bgControls.size(); ++i) {
                InstanceHandle ctrl = m_bgControls[i];
                bool hasFillChild = ContainsHandle(bgCtrlsWithFill, ctrl);
                bool wantHideCtrl = active && !hasFillChild && ShouldHideElementLocked(ctrl, true, includeSecondary);
                if (wantHideCtrl || ContainsHandle(m_ctrlFallbackHidden, ctrl)) {
                    ctrlWork.push_back({ ctrl, wantHideCtrl });
                }
            }
            if (!active) {
                prevFallbackToRestore = m_ctrlFallbackHidden;
            }
        }

        BSTR bstrType = SysAllocString(L"Windows.Foundation.Double");
        BSTR bstrZero = SysAllocString(L"0");
        BSTR bstrOne = SysAllocString(L"1");
        if (bstrType && bstrZero && bstrOne) {
            for (size_t i = 0; i < rectWork.size(); ++i) {
                SetHandleOpacity(
                    vts, rectWork[i].first, m_rectOpacityPropIdx, rectWork[i].second,
                    bstrType, bstrZero, bstrOne, m_hiddenHandles);
            }
            for (size_t i = 0; i < ctrlWork.size(); ++i) {
                InstanceHandle ctrl = ctrlWork[i].first;
                bool wantHideCtrl = ctrlWork[i].second;
                if (wantHideCtrl) {
                    if (SetHandleOpacity(
                            vts, ctrl, m_ctrlOpacityPropIdx, true, bstrType, bstrZero, bstrOne, m_hiddenHandles)) {
                        SrwExGuard g(&m_lock);
                        AddUnique(m_ctrlFallbackHidden, ctrl);
                    }
                } else {
                    SetHandleOpacity(
                        vts, ctrl, m_ctrlOpacityPropIdx, false, bstrType, bstrZero, bstrOne, m_hiddenHandles);
                    SrwExGuard g(&m_lock);
                    RemoveHandle(m_ctrlFallbackHidden, ctrl);
                }
            }
            if (!active) {
                for (size_t i = 0; i < prevFallbackToRestore.size(); ++i) {
                    InstanceHandle ctrl = prevFallbackToRestore[i];
                    bool stillHidden = false;
                    {
                        SrwExGuard g(&m_lock);
                        stillHidden = ContainsHandle(m_ctrlFallbackHidden, ctrl);
                    }
                    if (stillHidden) {
                        SetHandleOpacity(
                            vts, ctrl, m_ctrlOpacityPropIdx, false, bstrType, bstrZero, bstrOne, m_hiddenHandles);
                        SrwExGuard g(&m_lock);
                        RemoveHandle(m_ctrlFallbackHidden, ctrl);
                    }
                }
            }
        }
        if (bstrType) SysFreeString(bstrType);
        if (bstrZero) SysFreeString(bstrZero);
        if (bstrOne) SysFreeString(bstrOne);
        vts->Release();
        m_applying.store(false, std::memory_order_release);
    }
};

class AutumnTapFactory final : public IClassFactory {
    std::atomic<long> m_refs{ 1 };
public:
    AutumnTapFactory() { g_dllRefs.fetch_add(1, std::memory_order_relaxed); }
    ~AutumnTapFactory() { g_dllRefs.fetch_sub(1, std::memory_order_relaxed); }

    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        *ppv = nullptr;
        if (riid == IID_IUnknown || riid == IID_IClassFactory) {
            *ppv = static_cast<IClassFactory*>(this);
            AddRef();
            return S_OK;
        }
        return E_NOINTERFACE;
    }

    ULONG STDMETHODCALLTYPE AddRef() override {
        return (ULONG)(m_refs.fetch_add(1, std::memory_order_relaxed) + 1);
    }

    ULONG STDMETHODCALLTYPE Release() override {
        long r = m_refs.fetch_sub(1, std::memory_order_acq_rel) - 1;
        if (r == 0) {
            delete this;
            return 0;
        }
        return (ULONG)r;
    }

    HRESULT STDMETHODCALLTYPE CreateInstance(IUnknown* pOuter, REFIID riid, void** ppv) override {
        if (pOuter) return CLASS_E_NOAGGREGATION;
        if (!ppv) return E_POINTER;
        auto* tap = new AutumnTap();
        HRESULT hr = tap->QueryInterface(riid, ppv);
        tap->Release();
        return hr;
    }

    HRESULT STDMETHODCALLTYPE LockServer(BOOL fLock) override {
        if (fLock) g_dllRefs.fetch_add(1, std::memory_order_relaxed);
        else g_dllRefs.fetch_sub(1, std::memory_order_relaxed);
        return S_OK;
    }
};

extern "C" BOOL WINAPI DllMain(HMODULE hMod, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_hMod = hMod;
        DisableThreadLibraryCalls(hMod);
    }
    return TRUE;
}

extern "C" HRESULT __stdcall DllGetClassObject(REFCLSID rclsid, REFIID riid, void** ppv) {
    if (rclsid != CLSID_AutumnXamlTap) {
        if (ppv) *ppv = nullptr;
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    auto* factory = new AutumnTapFactory();
    HRESULT hr = factory->QueryInterface(riid, ppv);
    factory->Release();
    return hr;
}

extern "C" HRESULT __stdcall DllCanUnloadNow() {
    return g_dllRefs.load(std::memory_order_acquire) == 0 ? S_OK : S_FALSE;
}

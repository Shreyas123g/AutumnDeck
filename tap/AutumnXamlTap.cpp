// AutumnXamlTap v7 — Minimal, order-independent Windows 11 multi-monitor taskbar background TAP.
// Design goals for 100% Explorer stability on Win11 24H2/25H2/26H2 (26100/26300+):
//   1. Wait for AdviseVisualTreeChange initial tree walk; if NO Taskbar.TaskbarFrame exists
//      on this XAML thread (e.g. Start/Search/Tooltip/Thumbnail/Explorer tabs), immediately
//      UnadviseVisualTreeChange and detach so non-taskbar UI threads run with ZERO hooks.
//   2. Strictly target `ScreenEdgeStroke` and `BackgroundFill` / `BackgroundStroke` rectangles
//      using order-independent ancestor lookup via an O(1) parent map (so out-of-order tree
//      notifications where BackgroundFill arrives before its parent Grid are never dropped).
//      Leave `Taskbar.TaskbarBackground` (`BackgroundControl`) untouched at Opacity=1 whenever
//      its `BackgroundFill` child is present (preserving DComp host transparency), falling back
//      to `BackgroundControl` ONLY if no `BackgroundFill` child exists.
//   3. Mutate ONLY `Opacity` ("0" when active, "1" on restore/detach) via coalesced async
//      messages on `AutumnTapMsgWndV7`, plus a one-shot settle pass for Win11 show animations.
//   4. Expose read-only `WM_APP_TAP_STATS` so AutumnDeck verifies live hidden-element counts
//      and `TaskbarFrameRepeater` presence before layering its pill overlay behind Shell_TrayWnd.
//   5. Zero synchronous disk file logging on Explorer's XAML thread.

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objbase.h>
#include <ocidl.h>
#include <oleauto.h>
#include <xamlOM.h>
#include <initguid.h>
#include <atomic>
#include <unordered_map>
#include <vector>

DEFINE_GUID(CLSID_AutumnXamlTap,
    0x9b4b6b71, 0x3f5d, 0x4b48, 0x9b, 0x72, 0x5c, 0x83, 0x12, 0xa0, 0xf0, 0x04);

#define WM_APP_TAP_APPLY    (WM_USER + 77)
#define WM_APP_TAP_DETACH   (WM_USER + 78)
#define WM_APP_TAP_SCHEDULE (WM_USER + 79)
#define WM_APP_TAP_VERSION  (WM_USER + 80)
#define WM_APP_TAP_STATS    (WM_USER + 81)
#define AUTUMN_TAP_PROTO_VER 7
#define TIMER_TAP_COALESCE  1
#define TIMER_TAP_SETTLE    2

struct TapSharedConfig {
    UINT32 version;
    UINT32 active;
    UINT32 tint_argb;
    UINT32 border_argb; // bit 0: 1 = include secondary taskbars, 0 = primary only
};

static std::atomic<long> g_dllRefs{ 0 };
static HMODULE g_hMod = nullptr;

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

class AutumnTap final : public IObjectWithSite, public IVisualTreeServiceCallback2 {
    std::atomic<long> m_refs{ 1 };
    IVisualTreeService* m_vts = nullptr;
    IUnknown* m_site = nullptr;
    HWND m_msgWnd = nullptr;

    std::vector<InstanceHandle> m_taskbarFrames;
    std::vector<InstanceHandle> m_repeaters;
    std::vector<InstanceHandle> m_bgControls;
    std::vector<InstanceHandle> m_bgContainers;
    std::vector<InstanceHandle> m_edgeRects;
    std::vector<InstanceHandle> m_candidateFillRects;
    std::vector<InstanceHandle> m_candidateStrokeRects;
    std::vector<InstanceHandle> m_hiddenHandles;
    std::vector<InstanceHandle> m_ctrlFallbackHidden;
    std::unordered_map<InstanceHandle, InstanceHandle> m_parentMap;

    int m_rectOpacityPropIdx = -1;
    int m_ctrlOpacityPropIdx = -1;
    bool m_inTreeInit = false;
    bool m_applying = false;
    TapSharedConfig m_lastCfg{ 7, 1, 0, 1 };

public:
    AutumnTap() {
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

        m_inTreeInit = true;
        hr = m_vts->AdviseVisualTreeChange(this);
        m_inTreeInit = false;

        // If this XAML dispatcher thread does not host Taskbar.TaskbarFrame (e.g. tooltips,
        // hover thumbnails, Start menu, flyouts, or Explorer windows), detach immediately so
        // zero hooks remain active on unrelated UI threads.
        if (FAILED(hr) || m_taskbarFrames.empty()) {
            Shutdown();
            return S_OK;
        }

        TapSharedConfig cfg{ 7, 1, 0, 1 };
        if (ReadSharedConfig(cfg)) {
            m_lastCfg = cfg;
        }
        EnsureMsgWnd();
        if (m_msgWnd) {
            // wp=2: self-apply using shared config (defaulting active=1 if mapping unreadable).
            PostMessageW(m_msgWnd, WM_APP_TAP_APPLY, 2, (LPARAM)(m_lastCfg.border_argb & 1));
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
        if (mutationType == Add) {
            if (element.Handle != 0 && relation.Parent != 0) {
                SetParentLink(element.Handle, relation.Parent);
            }
            bool addedBg = false;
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
                // Record regardless of parent arrival order; ancestor ownership under
                // Taskbar.TaskbarBackground / TaskbarFrame is verified via m_parentMap at apply time.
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
                    // A parent Grid can arrive AFTER its BackgroundFill/BackgroundStroke children;
                    // schedule apply so previously unlinked candidates resolve immediately.
                    addedBg = true;
                }
            }

            if (addedBg && !m_inTreeInit && m_msgWnd && m_lastCfg.active) {
                PostMessageW(m_msgWnd, WM_APP_TAP_SCHEDULE, 0, 0);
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
            m_parentMap.erase(element.Handle);
        }
        return S_OK;
    }

    // IVisualTreeServiceCallback2
    HRESULT STDMETHODCALLTYPE OnElementStateChanged(
        InstanceHandle element,
        VisualElementState /*elementState*/,
        LPCWSTR /*context*/) override {
        if (m_applying || !m_msgWnd || !m_lastCfg.active) {
            return S_OK;
        }
        const bool isRect = ContainsHandle(m_edgeRects, element) ||
                            ContainsHandle(m_candidateFillRects, element) ||
                            ContainsHandle(m_candidateStrokeRects, element);
        const bool isContainer = ContainsHandle(m_bgControls, element) ||
                                 ContainsHandle(m_taskbarFrames, element);
        if (!isRect && !isContainer) {
            return S_OK;
        }
        if (isRect) {
            RemoveHandle(m_hiddenHandles, element);
        } else {
            m_hiddenHandles.clear();
        }
        PostMessageW(m_msgWnd, WM_APP_TAP_SCHEDULE, 0, 0);
        return S_OK;
    }

private:
    void SetParentLink(InstanceHandle child, InstanceHandle parent) {
        auto it = m_parentMap.find(child);
        if (it != m_parentMap.end()) {
            it->second = parent;
            return;
        }
        if (m_parentMap.size() < 16384) {
            m_parentMap.emplace(child, parent);
        }
    }

    InstanceHandle FindParent(InstanceHandle child) const {
        auto it = m_parentMap.find(child);
        return (it != m_parentMap.end()) ? it->second : 0;
    }

    InstanceHandle FindOwnerTaskbarFrame(InstanceHandle h) const {
        InstanceHandle cur = h;
        for (int depth = 0; depth < 20 && cur != 0; ++depth) {
            if (ContainsHandle(m_taskbarFrames, cur)) {
                return cur;
            }
            cur = FindParent(cur);
        }
        return 0;
    }

    InstanceHandle FindOwnerBgControl(InstanceHandle h) const {
        InstanceHandle cur = h;
        for (int depth = 0; depth < 16 && cur != 0; ++depth) {
            if (ContainsHandle(m_bgControls, cur)) {
                return cur;
            }
            cur = FindParent(cur);
        }
        return 0;
    }

    bool IsScopedTaskbarBgRect(InstanceHandle h) const {
        return FindOwnerBgControl(h) != 0 || FindOwnerTaskbarFrame(h) != 0;
    }

    bool ShouldHideElement(InstanceHandle h, bool active, bool includeSecondary) const {
        if (!active) return false;
        if (includeSecondary || m_taskbarFrames.size() <= 1) return true;
        InstanceHandle owner = FindOwnerTaskbarFrame(h);
        if (owner == 0) return true;
        return owner == m_taskbarFrames[0];
    }

    LRESULT PackStats() const {
        UINT32 frames = (UINT32)(m_taskbarFrames.size() > 255 ? 255 : m_taskbarFrames.size());
        UINT32 ctrls = (UINT32)(m_bgControls.size() > 255 ? 255 : m_bgControls.size());
        size_t resolvedRects = m_edgeRects.size();
        for (size_t i = 0; i < m_candidateFillRects.size(); ++i) {
            if (IsScopedTaskbarBgRect(m_candidateFillRects[i])) resolvedRects++;
        }
        for (size_t i = 0; i < m_candidateStrokeRects.size(); ++i) {
            if (IsScopedTaskbarBgRect(m_candidateStrokeRects[i])) resolvedRects++;
        }
        UINT32 rects = (UINT32)(resolvedRects > 255 ? 255 : resolvedRects);
        UINT32 hidden = (UINT32)(m_hiddenHandles.size() > 127 ? 127 : m_hiddenHandles.size());
        UINT32 repBit = m_repeaters.empty() ? 0u : 0x80000000u;
        UINT32 packed = repBit | (hidden << 24) | (rects << 16) | (ctrls << 8) | frames;
        return (LRESULT)(ULONG_PTR)packed;
    }

    static bool ReadSharedConfig(TapSharedConfig& outCfg) {
        HANDLE hMap = OpenFileMappingW(FILE_MAP_READ, FALSE, L"Local\\AutumnTaskbarTapCfg");
        if (!hMap) return false;
        const void* view = MapViewOfFile(hMap, FILE_MAP_READ, 0, 0, sizeof(TapSharedConfig));
        bool ok = false;
        if (view) {
            outCfg = *(const TapSharedConfig*)view;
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
        wc.lpszClassName = L"AutumnTapMsgWndV7";
        RegisterClassExW(&wc);
        m_msgWnd = CreateWindowExW(
            0, L"AutumnTapMsgWndV7", L"AutumnTapCtrlV7",
            0, 0, 0, 0, 0, HWND_MESSAGE, nullptr, wc.hInstance, this);
    }

    void Shutdown() {
        if (m_msgWnd) {
            KillTimer(m_msgWnd, TIMER_TAP_COALESCE);
            KillTimer(m_msgWnd, TIMER_TAP_SETTLE);
            DestroyWindow(m_msgWnd);
            m_msgWnd = nullptr;
        }
        if (m_vts) {
            m_vts->UnadviseVisualTreeChange(this);
            m_vts->Release();
            m_vts = nullptr;
        }
        if (m_site) {
            m_site->Release();
            m_site = nullptr;
        }
        m_taskbarFrames.clear();
        m_repeaters.clear();
        m_bgControls.clear();
        m_bgContainers.clear();
        m_edgeRects.clear();
        m_candidateFillRects.clear();
        m_candidateStrokeRects.clear();
        m_hiddenHandles.clear();
        m_ctrlFallbackHidden.clear();
        m_parentMap.clear();
        m_rectOpacityPropIdx = -1;
        m_ctrlOpacityPropIdx = -1;
    }

    static LRESULT CALLBACK MsgWndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
        if (msg == WM_NCCREATE) {
            auto* cs = (const CREATESTRUCTW*)lp;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (LONG_PTR)cs->lpCreateParams);
            return TRUE;
        }
        auto* self = (AutumnTap*)GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if (!self) return DefWindowProcW(hwnd, msg, wp, lp);

        if (msg == WM_APP_TAP_VERSION) {
            return AUTUMN_TAP_PROTO_VER;
        }
        if (msg == WM_APP_TAP_STATS) {
            return self->PackStats();
        }
        if (msg == WM_APP_TAP_APPLY) {
            KillTimer(hwnd, TIMER_TAP_COALESCE);
            KillTimer(hwnd, TIMER_TAP_SETTLE);
            TapSharedConfig cfg = self->m_lastCfg;
            if (wp == 1) {
                // Explicit activation from TapBridge: never let a stale shared-memory active=0
                // (e.g. from another session/packaged namespace) cancel activation.
                ReadSharedConfig(cfg);
                cfg.active = 1;
                cfg.border_argb = (UINT32)(lp & 1);
            } else if (wp == 2) {
                // Self-apply from SetSite: read shared config, defaulting active=1 if unreadable.
                if (!ReadSharedConfig(cfg)) {
                    cfg.active = 1;
                    cfg.border_argb = (UINT32)(lp & 1);
                }
            } else {
                cfg.active = 0;
                cfg.border_argb = 1;
            }
            self->m_hiddenHandles.clear();
            self->m_lastCfg = cfg;
            self->ApplyOpacityToBgTargets(cfg.active != 0, (cfg.border_argb & 1) != 0);
            if (cfg.active != 0) {
                // One-shot settle pass catches Win11 VisualStateManager animations after
                // Shell_TrayWnd unhide (e.g. switching from Virtual Dock back to Native Taskbar).
                SetTimer(hwnd, TIMER_TAP_SETTLE, 260, nullptr);
            }
            return self->PackStats();
        }
        if (msg == WM_APP_TAP_SCHEDULE) {
            SetTimer(hwnd, TIMER_TAP_COALESCE, 90, nullptr);
            return 1;
        }
        if (msg == WM_TIMER && (wp == TIMER_TAP_COALESCE || wp == TIMER_TAP_SETTLE)) {
            KillTimer(hwnd, wp);
            if (self->m_lastCfg.active) {
                if (wp == TIMER_TAP_SETTLE) {
                    self->m_hiddenHandles.clear();
                }
                self->ApplyOpacityToBgTargets(true, (self->m_lastCfg.border_argb & 1) != 0);
            }
            return 0;
        }
        if (msg == WM_APP_TAP_DETACH) {
            KillTimer(hwnd, TIMER_TAP_COALESCE);
            KillTimer(hwnd, TIMER_TAP_SETTLE);
            self->m_lastCfg.active = 0;
            self->m_hiddenHandles.clear();
            self->ApplyOpacityToBgTargets(false, true);
            return 1;
        }
        return DefWindowProcW(hwnd, msg, wp, lp);
    }

    int ResolveOpacityPropIndex(InstanceHandle handle, int& cacheSlot) {
        if (cacheSlot >= 0) return cacheSlot;
        if (!m_vts) return -1;
        unsigned int srcCount = 0, propCount = 0;
        PropertyChainSource* sources = nullptr;
        PropertyChainValue* props = nullptr;
        if (FAILED(m_vts->GetPropertyValuesChain(handle, &srcCount, &sources, &propCount, &props))) {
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

    bool SetHandleOpacity(
        InstanceHandle h,
        int& propCache,
        bool wantHide,
        BSTR bstrType,
        BSTR bstrZero,
        BSTR bstrOne) {
        if (wantHide && ContainsHandle(m_hiddenHandles, h)) {
            return true;
        }
        int idx = ResolveOpacityPropIndex(h, propCache);
        if (idx < 0) return false;
        InstanceHandle valInst = 0;
        if (SUCCEEDED(m_vts->CreateInstance(bstrType, wantHide ? bstrZero : bstrOne, &valInst)) && valInst) {
            if (SUCCEEDED(m_vts->SetProperty(h, valInst, (unsigned int)idx))) {
                if (wantHide) {
                    AddUnique(m_hiddenHandles, h);
                } else {
                    RemoveHandle(m_hiddenHandles, h);
                }
                return true;
            }
        }
        return false;
    }

    void ApplyOpacityToBgTargets(bool active, bool includeSecondary) {
        if (!m_vts || m_applying) return;

        std::vector<InstanceHandle> rects;
        rects.reserve(m_edgeRects.size() + m_candidateFillRects.size() + m_candidateStrokeRects.size());
        for (size_t i = 0; i < m_edgeRects.size(); ++i) {
            AddUnique(rects, m_edgeRects[i]);
        }

        std::vector<InstanceHandle> bgCtrlsWithFill;
        for (size_t i = 0; i < m_candidateFillRects.size(); ++i) {
            InstanceHandle h = m_candidateFillRects[i];
            InstanceHandle ownerCtrl = FindOwnerBgControl(h);
            if (ownerCtrl != 0) {
                AddUnique(bgCtrlsWithFill, ownerCtrl);
                AddUnique(rects, h);
            } else if (FindOwnerTaskbarFrame(h) != 0) {
                AddUnique(rects, h);
            }
        }
        for (size_t i = 0; i < m_candidateStrokeRects.size(); ++i) {
            InstanceHandle h = m_candidateStrokeRects[i];
            if (IsScopedTaskbarBgRect(h)) {
                AddUnique(rects, h);
            }
        }

        auto ctrls = m_bgControls;
        auto prevFallbackCtrls = m_ctrlFallbackHidden;
        if (rects.empty() && ctrls.empty() && prevFallbackCtrls.empty()) return;

        m_applying = true;
        BSTR bstrType = SysAllocString(L"Windows.Foundation.Double");
        BSTR bstrZero = SysAllocString(L"0");
        BSTR bstrOne = SysAllocString(L"1");
        if (bstrType && bstrZero && bstrOne) {
            // 1. Primary surgical pass (v5-proven): hide ScreenEdgeStroke, BackgroundFill,
            //    and BackgroundStroke rectangles without touching BackgroundControl itself.
            for (size_t i = 0; i < rects.size(); ++i) {
                InstanceHandle h = rects[i];
                bool wantHide = ShouldHideElement(h, active, includeSecondary);
                SetHandleOpacity(h, m_rectOpacityPropIdx, wantHide, bstrType, bstrZero, bstrOne);
            }

            // 2. Fallback pass for Taskbar.TaskbarBackground (`BackgroundControl`):
            //    ONLY hide BackgroundControl if it has NO discovered BackgroundFill child.
            //    If BackgroundFill IS present (or restoring active=false), keep/restore
            //    BackgroundControl at Opacity=1 so DComp host transparency never goes black.
            for (size_t i = 0; i < ctrls.size(); ++i) {
                InstanceHandle ctrl = ctrls[i];
                bool hasFillChild = ContainsHandle(bgCtrlsWithFill, ctrl);
                bool wantHideCtrl = active && !hasFillChild && ShouldHideElement(ctrl, true, includeSecondary);
                if (wantHideCtrl) {
                    if (SetHandleOpacity(ctrl, m_ctrlOpacityPropIdx, true, bstrType, bstrZero, bstrOne)) {
                        AddUnique(m_ctrlFallbackHidden, ctrl);
                    }
                } else if (ContainsHandle(m_ctrlFallbackHidden, ctrl)) {
                    SetHandleOpacity(ctrl, m_ctrlOpacityPropIdx, false, bstrType, bstrZero, bstrOne);
                    RemoveHandle(m_ctrlFallbackHidden, ctrl);
                }
            }
            if (!active) {
                for (size_t i = 0; i < prevFallbackCtrls.size(); ++i) {
                    InstanceHandle ctrl = prevFallbackCtrls[i];
                    if (ContainsHandle(m_ctrlFallbackHidden, ctrl)) {
                        SetHandleOpacity(ctrl, m_ctrlOpacityPropIdx, false, bstrType, bstrZero, bstrOne);
                        RemoveHandle(m_ctrlFallbackHidden, ctrl);
                    }
                }
            }
        }
        if (bstrType) SysFreeString(bstrType);
        if (bstrZero) SysFreeString(bstrZero);
        if (bstrOne) SysFreeString(bstrOne);
        m_applying = false;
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

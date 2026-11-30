#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objbase.h>
#include <ocidl.h>
#include <oleauto.h>
#include <xamlOM.h>
#include <initguid.h>
#include <vector>
#include <string>
#include <cstdio>

// {9B4B6B71-3F5D-4B48-9B72-5C8312A0F004}
// v4: Strict TaskbarFrame/TaskbarBackground ancestor scoping (never hides hover preview
// BackgroundBorder/BackgroundFill outside taskbar), filtered OnElementStateChanged, and
// idempotent apply tracking to prevent Explorer XAML UI-thread feedback storms & hangs.
DEFINE_GUID(CLSID_AutumnXamlTap,
    0x9b4b6b71, 0x3f5d, 0x4b48, 0x9b, 0x72, 0x5c, 0x83, 0x12, 0xa0, 0xf0, 0x04);

#define WM_APP_TAP_APPLY    (WM_USER + 77)
#define WM_APP_TAP_DETACH   (WM_USER + 78)
#define WM_APP_TAP_SCHEDULE (WM_USER + 79)
#define WM_APP_TAP_VERSION  (WM_USER + 80)
#define AUTUMN_TAP_PROTO_VER 4
#define TIMER_TAP_COALESCE  1

struct TapSharedConfig {
    DWORD version;
    DWORD active;       // 1 = apply transparent/custom fill, 0 = restore native
    DWORD tint_argb;    // 0xAARRGGBB for BackgroundFill SolidColorBrush (0x00000000 = pure clear)
    DWORD border_argb;  // reserved
};

static HMODULE g_hModule = nullptr;
static LONG g_dllRefs = 0;

static bool ReadSharedConfig(TapSharedConfig& out) {
    HANDLE hMap = OpenFileMappingW(FILE_MAP_READ, FALSE, L"Local\\AutumnTaskbarTapCfg");
    if (!hMap) return false;
    auto* ptr = (TapSharedConfig*)MapViewOfFile(hMap, FILE_MAP_READ, 0, 0, sizeof(TapSharedConfig));
    if (ptr) {
        out = *ptr;
        UnmapViewOfFile(ptr);
        CloseHandle(hMap);
        return true;
    }
    CloseHandle(hMap);
    return false;
}

static void WriteDiagLog(const wchar_t* line) {
    wchar_t tmp[MAX_PATH];
    DWORD len = GetTempPathW(MAX_PATH, tmp);
    if (len == 0 || len >= MAX_PATH - 32) return;
    wcscat_s(tmp, L"autumn_tap_diag.log");
    HANDLE h = CreateFileW(tmp, FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (h != INVALID_HANDLE_VALUE) {
        LARGE_INTEGER sz = {};
        if (GetFileSizeEx(h, &sz) && sz.QuadPart > 65536) {
            SetFilePointer(h, 0, nullptr, FILE_BEGIN);
            SetEndOfFile(h);
        }
        char buf[1024];
        int n = WideCharToMultiByte(CP_UTF8, 0, line, -1, buf, sizeof(buf) - 3, nullptr, nullptr);
        if (n > 1) {
            buf[n - 1] = '\r';
            buf[n] = '\n';
            DWORD wr = 0;
            WriteFile(h, buf, (DWORD)(n + 1), &wr, nullptr);
        }
        CloseHandle(h);
    }
}

static void FormatColorHex(DWORD argb, wchar_t* out, size_t cch) {
    swprintf_s(out, cch, L"#%08X", argb);
}

class AutumnTap final : public IObjectWithSite, public IVisualTreeServiceCallback2 {
    LONG m_refs = 1;
    IUnknown* m_site = nullptr;
    IVisualTreeService* m_vts = nullptr;
    HWND m_msgWnd = nullptr;
    // Strictly scoped to Taskbar.TaskbarFrame -> RootGrid / Taskbar.TaskbarBackground
    std::vector<InstanceHandle> m_taskbarFrameRoots;
    std::vector<InstanceHandle> m_taskbarBgContainers;
    std::vector<InstanceHandle> m_bgFills;
    std::vector<InstanceHandle> m_bgStrokes;
    std::vector<InstanceHandle> m_bgStrokeRects;
    std::vector<InstanceHandle> m_taskbarFrames;
    // Modification tracking for non-destructive restore and idempotent apply
    std::vector<InstanceHandle> m_opacityModified;
    std::vector<InstanceHandle> m_visibilityModified;
    std::vector<InstanceHandle> m_brushModified;
    std::vector<InstanceHandle> m_strokeBrushModified;
    std::vector<InstanceHandle> m_heightModified;
    std::vector<InstanceHandle> m_frameBorderModified;
    std::vector<InstanceHandle> m_frameThicknessModified;
    std::vector<InstanceHandle> m_appliedActiveHandles;
    DWORD m_appliedTint = 0xFFFFFFFF;
    bool m_advised = false;
    bool m_inTreeInit = false;
    bool m_loggedApply = false;
    bool m_everTouchedBrush = false;
    bool m_applying = false;
    int m_loggedDiagCount = 0;
    TapSharedConfig m_lastCfg = { 1, 0, 0x00000000, 0 };

public:
    AutumnTap() { InterlockedIncrement(&g_dllRefs); }
    ~AutumnTap() {
        Cleanup();
        InterlockedDecrement(&g_dllRefs);
    }

    // IUnknown
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == IID_IUnknown || riid == IID_IObjectWithSite) {
            *ppv = static_cast<IObjectWithSite*>(this);
        } else if (riid == __uuidof(IVisualTreeServiceCallback) || riid == __uuidof(IVisualTreeServiceCallback2)) {
            *ppv = static_cast<IVisualTreeServiceCallback2*>(this);
        } else {
            *ppv = nullptr;
            return E_NOINTERFACE;
        }
        AddRef();
        return S_OK;
    }

    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&m_refs); }
    ULONG STDMETHODCALLTYPE Release() override {
        LONG r = InterlockedDecrement(&m_refs);
        if (r == 0) delete this;
        return r;
    }

    // IObjectWithSite
    HRESULT STDMETHODCALLTYPE SetSite(IUnknown* pUnkSite) override {
        if (m_site) {
            m_site->Release();
            m_site = nullptr;
        }
        if (m_vts) {
            if (m_advised) {
                m_vts->UnadviseVisualTreeChange(this);
                m_advised = false;
            }
            m_vts->Release();
            m_vts = nullptr;
        }
        if (!pUnkSite) {
            Cleanup();
            return S_OK;
        }
        m_site = pUnkSite;
        m_site->AddRef();

        HRESULT hr = pUnkSite->QueryInterface(__uuidof(IVisualTreeService), (void**)&m_vts);
        if (SUCCEEDED(hr) && m_vts) {
            WriteDiagLog(L"v4 SetSite: Acquired IVisualTreeService");
            m_inTreeInit = true;
            hr = m_vts->AdviseVisualTreeChange(this);
            m_inTreeInit = false;
            if (SUCCEEDED(hr)) {
                m_advised = true;
                WriteDiagLog(L"v4 SetSite: AdviseVisualTreeChange OK");
                EnsureMsgWindow();
                ApplyAllIfActive();
            } else {
                wchar_t msg[128];
                swprintf_s(msg, L"v4 SetSite: AdviseVisualTreeChange FAILED 0x%08X", (unsigned)hr);
                WriteDiagLog(msg);
            }
        } else {
            wchar_t msg[128];
            swprintf_s(msg, L"v4 SetSite: QI IVisualTreeService FAILED 0x%08X", (unsigned)hr);
            WriteDiagLog(msg);
        }
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE GetSite(REFIID riid, void** ppvSite) override {
        if (!ppvSite) return E_POINTER;
        *ppvSite = nullptr;
        return m_site ? m_site->QueryInterface(riid, ppvSite) : E_FAIL;
    }

    static bool IsTaskbarFrameType(const wchar_t* name, const wchar_t* typeName) {
        if (typeName && wcsstr(typeName, L"TaskbarFrame") != nullptr) return true;
        if (name && wcscmp(name, L"TaskbarFrame") == 0) return true;
        return false;
    }

    static bool IsTaskbarBgContainer(const wchar_t* name, const wchar_t* typeName) {
        if (typeName && wcsstr(typeName, L"TaskbarBackground") != nullptr) return true;
        if (name && (wcscmp(name, L"TaskbarBackground") == 0
            || wcscmp(name, L"BackgroundControl") == 0)) {
            // Require TaskbarBackground type for BackgroundControl if typeName is present
            if (name && wcscmp(name, L"BackgroundControl") == 0 && typeName
                && wcsstr(typeName, L"TaskbarBackground") == nullptr) {
                return false;
            }
            return true;
        }
        return false;
    }

    // Strictly match taskbar edge/stroke shapes ONLY (never generic BackgroundBorder from
    // taskbar hover thumbnail popups, tooltips, Start, or overflow islands).
    static bool IsTaskbarStrokeName(const wchar_t* name) {
        if (!name) return false;
        return wcscmp(name, L"BackgroundStroke") == 0
            || wcscmp(name, L"ScreenEdgeStroke") == 0
            || wcscmp(name, L"TopBorder") == 0
            || wcscmp(name, L"BackgroundTopBorder") == 0
            || wcscmp(name, L"TaskbarBackgroundBorder") == 0
            || wcscmp(name, L"AccentColorBackgroundStroke") == 0
            || wcsstr(name, L"BackgroundStroke") != nullptr
            || wcsstr(name, L"ScreenEdge") != nullptr
            || wcsstr(name, L"EdgeStroke") != nullptr
            || wcsstr(name, L"TopStroke") != nullptr;
    }

    static bool IsShapeStrokeType(const wchar_t* typeName, bool allowBorder) {
        if (!typeName) return false;
        if (wcsstr(typeName, L"Rectangle") != nullptr
            || wcsstr(typeName, L"Shapes.Line") != nullptr
            || wcscmp(typeName, L"Line") == 0) {
            return true;
        }
        return allowBorder && wcsstr(typeName, L"Border") != nullptr;
    }

    // IVisualTreeServiceCallback
    HRESULT STDMETHODCALLTYPE OnVisualTreeChange(
        ParentChildRelation relation,
        VisualElement element,
        VisualMutationType mutationType) override
    {
        if (mutationType == Add) {
            const bool isFrame = IsTaskbarFrameType(element.Name, element.Type);
            const bool parentIsFrameRoot = ContainsHandle(m_taskbarFrameRoots, relation.Parent);
            const bool inBgContainer = ContainsHandle(m_taskbarBgContainers, relation.Parent);
            const bool isBgContainer = IsTaskbarBgContainer(element.Name, element.Type);

            if (isFrame) {
                EnsureMsgWindow();
                AddUnique(m_taskbarFrameRoots, element.Handle);
                AddUnique(m_taskbarFrames, element.Handle);
                if (m_loggedDiagCount < 16) {
                    m_loggedDiagCount++;
                    wchar_t line[256];
                    swprintf_s(line, L"v4 TaskbarFrame handle=%llu type=%s",
                        (unsigned long long)element.Handle,
                        element.Type ? element.Type : L"");
                    WriteDiagLog(line);
                }
            } else if (parentIsFrameRoot && element.Name && wcscmp(element.Name, L"RootGrid") == 0) {
                // Only track RootGrid when it is a direct child of Taskbar.TaskbarFrame
                AddUnique(m_taskbarFrameRoots, element.Handle);
            }

            if (isBgContainer
                || (inBgContainer && element.Type
                    && (wcsstr(element.Type, L"Grid") != nullptr
                        || wcsstr(element.Type, L"Panel") != nullptr
                        || wcsstr(element.Type, L"Border") != nullptr)))
            {
                AddUnique(m_taskbarBgContainers, element.Handle);
                if (isBgContainer) {
                    EnsureMsgWindow();
                    AddUnique(m_taskbarFrames, element.Handle);
                }
            }

            const bool inTaskbarBg = inBgContainer || isBgContainer;
            const bool inTaskbarScope = inTaskbarBg || parentIsFrameRoot;

            // STRICT SCOPING: Only touch BackgroundFill and Stroke elements that actually belong
            // to Taskbar.TaskbarFrame / Taskbar.TaskbarBackground. Never touch popups/thumbnails!
            const bool isBgFill = inTaskbarBg
                && element.Name
                && wcscmp(element.Name, L"BackgroundFill") == 0;
            const bool isNamedStroke = inTaskbarScope && IsTaskbarStrokeName(element.Name);
            const bool isUnnamedBgShape = !isBgFill
                && inBgContainer
                && IsShapeStrokeType(element.Type, true);

            bool scheduleAsync = false;
            if (isBgFill) {
                EnsureMsgWindow();
                AddUnique(m_bgFills, element.Handle);
                RemoveHandle(m_appliedActiveHandles, element.Handle);
                if (m_loggedDiagCount < 24) {
                    m_loggedDiagCount++;
                    wchar_t line[256];
                    swprintf_s(line, L"v4 BackgroundFill handle=%llu parent=%llu",
                        (unsigned long long)element.Handle,
                        (unsigned long long)relation.Parent);
                    WriteDiagLog(line);
                }
                scheduleAsync = true;
            } else if (isNamedStroke || isUnnamedBgShape) {
                EnsureMsgWindow();
                AddUnique(m_bgStrokes, element.Handle);
                RemoveHandle(m_appliedActiveHandles, element.Handle);
                if (IsShapeStrokeType(element.Type, false) || isNamedStroke) {
                    AddUnique(m_bgStrokeRects, element.Handle);
                }
                if (m_loggedDiagCount < 24) {
                    m_loggedDiagCount++;
                    wchar_t line[256];
                    swprintf_s(line, L"v4 TaskbarStroke handle=%llu name=%s inBg=%d",
                        (unsigned long long)element.Handle,
                        element.Name ? element.Name : L"(unnamed)",
                        inBgContainer ? 1 : 0);
                    WriteDiagLog(line);
                }
                scheduleAsync = true;
            } else if (isFrame || isBgContainer) {
                RemoveHandle(m_appliedActiveHandles, element.Handle);
                scheduleAsync = true;
            }

            if (scheduleAsync && !m_inTreeInit && m_msgWnd && m_lastCfg.active) {
                PostMessageW(m_msgWnd, WM_APP_TAP_SCHEDULE, 0, 0);
            }
        } else if (mutationType == Remove) {
            RemoveHandle(m_taskbarFrameRoots, element.Handle);
            RemoveHandle(m_taskbarBgContainers, element.Handle);
            RemoveHandle(m_bgFills, element.Handle);
            RemoveHandle(m_bgStrokes, element.Handle);
            RemoveHandle(m_bgStrokeRects, element.Handle);
            RemoveHandle(m_taskbarFrames, element.Handle);
            RemoveHandle(m_opacityModified, element.Handle);
            RemoveHandle(m_visibilityModified, element.Handle);
            RemoveHandle(m_brushModified, element.Handle);
            RemoveHandle(m_strokeBrushModified, element.Handle);
            RemoveHandle(m_heightModified, element.Handle);
            RemoveHandle(m_frameBorderModified, element.Handle);
            RemoveHandle(m_frameThicknessModified, element.Handle);
            RemoveHandle(m_appliedActiveHandles, element.Handle);
        }
        return S_OK;
    }

    // IVisualTreeServiceCallback2
    HRESULT STDMETHODCALLTYPE OnElementStateChanged(
        InstanceHandle element,
        VisualElementState elementState,
        LPCWSTR context) override
    {
        (void)elementState;
        (void)context;
        // CRITICAL: Filter strictly to tracked taskbar elements and only when TAP is active.
        // Ignoring unrelated Explorer hover/thumbnail/flyout state transitions eliminates the
        // 80ms XAML UI-thread feedback storm that caused Explorer AppHangB1 freezes.
        if (m_applying || !m_msgWnd || !m_lastCfg.active) {
            return S_OK;
        }
        const bool isTracked = ContainsHandle(m_bgFills, element)
            || ContainsHandle(m_bgStrokes, element)
            || ContainsHandle(m_taskbarFrames, element)
            || ContainsHandle(m_taskbarBgContainers, element);
        if (isTracked) {
            // Mark only the affected tracked handle(s) for re-assertion (e.g. theme/VisualState change)
            if (ContainsHandle(m_taskbarBgContainers, element) || ContainsHandle(m_taskbarFrames, element)) {
                m_appliedActiveHandles.clear();
            } else {
                RemoveHandle(m_appliedActiveHandles, element);
            }
            PostMessageW(m_msgWnd, WM_APP_TAP_SCHEDULE, 0, 0);
        }
        return S_OK;
    }

private:
    static void AddUnique(std::vector<InstanceHandle>& vec, InstanceHandle h) {
        for (auto x : vec) if (x == h) return;
        vec.push_back(h);
    }

    static bool ContainsHandle(const std::vector<InstanceHandle>& vec, InstanceHandle h) {
        for (auto x : vec) if (x == h) return true;
        return false;
    }

    static bool RemoveHandleBool(std::vector<InstanceHandle>& vec, InstanceHandle h) {
        for (size_t i = 0; i < vec.size(); ++i) {
            if (vec[i] == h) {
                vec[i] = vec.back();
                vec.pop_back();
                return true;
            }
        }
        return false;
    }

    static void RemoveHandle(std::vector<InstanceHandle>& vec, InstanceHandle h) {
        RemoveHandleBool(vec, h);
    }

    void EnsureMsgWindow() {
        if (m_msgWnd) return;
        WNDCLASSEXW wc = {};
        wc.cbSize = sizeof(wc);
        wc.lpfnWndProc = MsgWndProc;
        wc.hInstance = g_hModule;
        wc.lpszClassName = L"AutumnTapMsgWndV4";
        RegisterClassExW(&wc);
        m_msgWnd = CreateWindowExW(
            0, L"AutumnTapMsgWndV4", L"AutumnTapCtrlV4",
            0, 0, 0, 0, 0, HWND_MESSAGE, nullptr, g_hModule, this
        );
    }

    void Cleanup() {
        if (m_msgWnd) {
            KillTimer(m_msgWnd, TIMER_TAP_COALESCE);
            DestroyWindow(m_msgWnd);
            m_msgWnd = nullptr;
        }
        m_taskbarFrameRoots.clear();
        m_taskbarBgContainers.clear();
        m_bgFills.clear();
        m_bgStrokes.clear();
        m_bgStrokeRects.clear();
        m_taskbarFrames.clear();
        m_opacityModified.clear();
        m_visibilityModified.clear();
        m_brushModified.clear();
        m_strokeBrushModified.clear();
        m_heightModified.clear();
        m_frameBorderModified.clear();
        m_frameThicknessModified.clear();
        m_appliedActiveHandles.clear();
        if (m_vts) {
            if (m_advised) {
                m_vts->UnadviseVisualTreeChange(this);
                m_advised = false;
            }
            m_vts->Release();
            m_vts = nullptr;
        }
        if (m_site) {
            m_site->Release();
            m_site = nullptr;
        }
    }

    static LRESULT CALLBACK MsgWndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
        auto* self = (AutumnTap*)GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if (msg == WM_NCCREATE) {
            auto* cs = (CREATESTRUCTW*)lp;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (LONG_PTR)cs->lpCreateParams);
            return TRUE;
        }
        if (self) {
            if (msg == WM_APP_TAP_VERSION) {
                return AUTUMN_TAP_PROTO_VER;
            }
            if (msg == WM_APP_TAP_APPLY) {
                KillTimer(hwnd, TIMER_TAP_COALESCE);
                self->ApplyAll(wp, lp);
                return 0;
            }
            if (msg == WM_APP_TAP_SCHEDULE) {
                SetTimer(hwnd, TIMER_TAP_COALESCE, 120, nullptr);
                return 0;
            }
            if (msg == WM_TIMER && wp == TIMER_TAP_COALESCE) {
                KillTimer(hwnd, TIMER_TAP_COALESCE);
                self->ApplyAllIfActive();
                return 0;
            }
            if (msg == WM_APP_TAP_DETACH) {
                KillTimer(hwnd, TIMER_TAP_COALESCE);
                TapSharedConfig restore = { 1, 0, 0, 0 };
                self->m_lastCfg = restore;
                self->m_appliedActiveHandles.clear();
                self->m_appliedTint = 0xFFFFFFFF;
                self->ApplyAllWith(restore);
                return self->m_everTouchedBrush ? 2 : 0;
            }
        }
        return DefWindowProcW(hwnd, msg, wp, lp);
    }

    int FindPropertyIndex(InstanceHandle handle, const wchar_t* propName) {
        if (!m_vts) return -1;
        unsigned int srcCount = 0, propCount = 0;
        PropertyChainSource* sources = nullptr;
        PropertyChainValue* props = nullptr;
        if (FAILED(m_vts->GetPropertyValuesChain(handle, &srcCount, &sources, &propCount, &props))) {
            return -1;
        }
        int found = -1;
        for (unsigned int i = 0; i < propCount; ++i) {
            if (found < 0 && props[i].PropertyName && wcscmp(props[i].PropertyName, propName) == 0) {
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
        return found;
    }

    void ApplyAll(WPARAM wp = 0, LPARAM lp = 0) {
        if (wp == 1) {
            m_lastCfg = { 1, 1, (DWORD)lp, 0 };
        } else if (wp == 2) {
            m_lastCfg = { 1, 0, (DWORD)lp, 0 };
        } else {
            TapSharedConfig cfg = m_lastCfg;
            if (ReadSharedConfig(cfg)) {
                m_lastCfg = cfg;
            }
        }
        if (!m_lastCfg.active || m_appliedTint != m_lastCfg.tint_argb) {
            m_appliedActiveHandles.clear();
        }
        ApplyAllWith(m_lastCfg);
    }

    void ApplyAllIfActive() {
        TapSharedConfig cfg = m_lastCfg;
        if (ReadSharedConfig(cfg)) {
            m_lastCfg = cfg;
        }
        if (m_lastCfg.active) {
            if (m_appliedTint != m_lastCfg.tint_argb) {
                m_appliedActiveHandles.clear();
            }
            ApplyAllWith(m_lastCfg);
        } else if (!m_opacityModified.empty()
            || !m_visibilityModified.empty()
            || !m_brushModified.empty()
            || !m_strokeBrushModified.empty()
            || !m_heightModified.empty()
            || !m_frameBorderModified.empty()
            || !m_frameThicknessModified.empty())
        {
            TapSharedConfig restore = { 1, 0, 0, 0 };
            m_appliedActiveHandles.clear();
            m_appliedTint = 0xFFFFFFFF;
            ApplyAllWith(restore);
        }
    }

    void ApplyAllWith(const TapSharedConfig& cfg) {
        if (m_applying) return;
        m_applying = true;
        // Snapshot vectors in case XAML mutates tree synchronously during SetProperty/ClearProperty
        auto fills = m_bgFills;
        auto strokes = m_bgStrokes;
        auto frames = m_taskbarFrames;
        for (auto h : fills) ApplyToFillWith(h, cfg);
        for (auto h : strokes) ApplyToStrokeWith(h, cfg);
        for (auto h : frames) ApplyToFrameBorderWith(h, cfg);
        if (cfg.active) {
            m_appliedTint = cfg.tint_argb;
        }
        m_applying = false;
    }

    bool SetPropByName(InstanceHandle h, const wchar_t* propName, const wchar_t* typeName, const wchar_t* valStr, HRESULT* outHrCreate = nullptr, HRESULT* outHrSet = nullptr) {
        if (!m_vts) return false;
        int idx = FindPropertyIndex(h, propName);
        if (idx < 0) return false;
        BSTR bType = SysAllocString(typeName);
        BSTR bVal = SysAllocString(valStr);
        InstanceHandle inst = 0;
        HRESULT hrC = m_vts->CreateInstance(bType, bVal, &inst);
        HRESULT hrS = E_FAIL;
        bool ok = false;
        if (SUCCEEDED(hrC) && inst) {
            hrS = m_vts->SetProperty(h, inst, (unsigned int)idx);
            ok = SUCCEEDED(hrS);
        }
        SysFreeString(bType);
        SysFreeString(bVal);
        if (outHrCreate) *outHrCreate = hrC;
        if (outHrSet) *outHrSet = hrS;
        return ok;
    }

    bool HideElementNonDestructive(InstanceHandle h) {
        HRESULT hrOpC = E_FAIL, hrOpS = E_FAIL;
        if (SetPropByName(h, L"Opacity", L"Windows.Foundation.Double", L"0", &hrOpC, &hrOpS)) {
            AddUnique(m_opacityModified, h);
            if (!m_loggedApply) {
                m_loggedApply = true;
                WriteDiagLog(L"v4 HideElementNonDestructive: Opacity=0 OK");
            }
            return true;
        }
        HRESULT hrVisC = E_FAIL, hrVisS = E_FAIL;
        if (SetPropByName(h, L"Visibility", L"Windows.UI.Xaml.Visibility", L"Collapsed", &hrVisC, &hrVisS) ||
            SetPropByName(h, L"Visibility", L"Windows.UI.Xaml.Visibility", L"1", &hrVisC, &hrVisS)) {
            AddUnique(m_visibilityModified, h);
            if (!m_loggedApply) {
                m_loggedApply = true;
                WriteDiagLog(L"v4 HideElementNonDestructive: Visibility=Collapsed OK");
            }
            return true;
        }
        return false;
    }

    bool IsElementModified(InstanceHandle h) const {
        return ContainsHandle(m_opacityModified, h)
            || ContainsHandle(m_visibilityModified, h)
            || ContainsHandle(m_brushModified, h);
    }

    void RestoreElementProps(InstanceHandle h, const wchar_t* brushPropPrimary, const wchar_t* brushPropFallback) {
        if (!m_vts) return;
        if (RemoveHandleBool(m_opacityModified, h)) {
            int opIdx = FindPropertyIndex(h, L"Opacity");
            if (opIdx >= 0) {
                SetPropByName(h, L"Opacity", L"Windows.Foundation.Double", L"1");
                m_vts->ClearProperty(h, (unsigned int)opIdx);
            }
        }
        if (RemoveHandleBool(m_visibilityModified, h)) {
            int visIdx = FindPropertyIndex(h, L"Visibility");
            if (visIdx >= 0) {
                if (!SetPropByName(h, L"Visibility", L"Windows.UI.Xaml.Visibility", L"Visible")) {
                    SetPropByName(h, L"Visibility", L"Windows.UI.Xaml.Visibility", L"0");
                }
                m_vts->ClearProperty(h, (unsigned int)visIdx);
            }
        }
        if (RemoveHandleBool(m_brushModified, h)) {
            int bIdx = FindPropertyIndex(h, brushPropPrimary);
            if (bIdx < 0) bIdx = FindPropertyIndex(h, brushPropFallback);
            if (bIdx >= 0) {
                m_vts->ClearProperty(h, (unsigned int)bIdx);
            }
        }
    }

    void ApplyToFillWith(InstanceHandle h, const TapSharedConfig& cfg) {
        if (!m_vts) return;
        if (!cfg.active) {
            RemoveHandle(m_appliedActiveHandles, h);
            if (IsElementModified(h)) {
                RestoreElementProps(h, L"Fill", L"Background");
            }
            return;
        }
        if (ContainsHandle(m_appliedActiveHandles, h) && m_appliedTint == cfg.tint_argb) {
            return;
        }
        // Pure transparent clear: hide non-destructively so Explorer's native AcrylicBrush is never overwritten.
        if ((cfg.tint_argb >> 24) == 0 && HideElementNonDestructive(h)) {
            AddUnique(m_appliedActiveHandles, h);
            return;
        }
        if (RemoveHandleBool(m_opacityModified, h)) {
            SetPropByName(h, L"Opacity", L"Windows.Foundation.Double", L"1");
        }
        const wchar_t* propName = L"Fill";
        int fillIdx = FindPropertyIndex(h, L"Fill");
        if (fillIdx < 0) {
            fillIdx = FindPropertyIndex(h, L"Background");
            propName = L"Background";
        }
        if (fillIdx < 0) return;
        wchar_t hex[16];
        FormatColorHex(cfg.tint_argb, hex, 16);
        if (SetPropByName(h, propName, L"Windows.UI.Xaml.Media.SolidColorBrush", hex)) {
            AddUnique(m_brushModified, h);
            AddUnique(m_appliedActiveHandles, h);
            m_everTouchedBrush = true;
        }
    }

    void ApplyToStrokeWith(InstanceHandle h, const TapSharedConfig& cfg) {
        if (!m_vts) return;
        if (!cfg.active) {
            RemoveHandle(m_appliedActiveHandles, h);
            if (IsElementModified(h)
                || ContainsHandle(m_strokeBrushModified, h)
                || ContainsHandle(m_heightModified, h)
                || ContainsHandle(m_frameThicknessModified, h))
            {
                RestoreElementProps(h, L"Fill", L"Stroke");
                if (RemoveHandleBool(m_strokeBrushModified, h)) {
                    const wchar_t* brushProps[] = { L"Fill", L"Stroke", L"BorderBrush", L"Background" };
                    for (const wchar_t* propName : brushProps) {
                        int bIdx = FindPropertyIndex(h, propName);
                        if (bIdx >= 0) {
                            m_vts->ClearProperty(h, (unsigned int)bIdx);
                        }
                    }
                }
                if (RemoveHandleBool(m_frameThicknessModified, h)) {
                    int tIdx = FindPropertyIndex(h, L"BorderThickness");
                    if (tIdx >= 0) {
                        m_vts->ClearProperty(h, (unsigned int)tIdx);
                    }
                }
                if (RemoveHandleBool(m_heightModified, h)) {
                    int hIdx = FindPropertyIndex(h, L"Height");
                    if (hIdx >= 0) {
                        m_vts->ClearProperty(h, (unsigned int)hIdx);
                    }
                }
            }
            return;
        }
        if (ContainsHandle(m_appliedActiveHandles, h)) {
            return;
        }
        if (SetPropByName(h, L"Opacity", L"Windows.Foundation.Double", L"0")) {
            AddUnique(m_opacityModified, h);
        }
        if (SetPropByName(h, L"Visibility", L"Windows.UI.Xaml.Visibility", L"Collapsed")
            || SetPropByName(h, L"Visibility", L"Windows.UI.Xaml.Visibility", L"1"))
        {
            AddUnique(m_visibilityModified, h);
        }
        const wchar_t* brushProps[] = { L"Fill", L"Stroke", L"BorderBrush", L"Background" };
        for (const wchar_t* propName : brushProps) {
            int idx = FindPropertyIndex(h, propName);
            if (idx >= 0) {
                if (SetPropByName(h, propName, L"Windows.UI.Xaml.Media.SolidColorBrush", L"#00000000")) {
                    AddUnique(m_strokeBrushModified, h);
                }
            }
        }
        if (FindPropertyIndex(h, L"BorderThickness") >= 0) {
            if (SetPropByName(h, L"BorderThickness", L"Windows.UI.Xaml.Thickness", L"0")) {
                AddUnique(m_frameThicknessModified, h);
            }
        }
        if (ContainsHandle(m_bgStrokeRects, h)) {
            if (SetPropByName(h, L"Height", L"Windows.Foundation.Double", L"0")) {
                AddUnique(m_heightModified, h);
            }
        }
        AddUnique(m_appliedActiveHandles, h);
    }

    void ApplyToFrameBorderWith(InstanceHandle h, const TapSharedConfig& cfg) {
        if (!m_vts) return;
        if (!cfg.active) {
            RemoveHandle(m_appliedActiveHandles, h);
            if (RemoveHandleBool(m_frameBorderModified, h)) {
                int bIdx = FindPropertyIndex(h, L"BorderBrush");
                if (bIdx >= 0) {
                    m_vts->ClearProperty(h, (unsigned int)bIdx);
                }
            }
            if (RemoveHandleBool(m_frameThicknessModified, h)) {
                int tIdx = FindPropertyIndex(h, L"BorderThickness");
                if (tIdx >= 0) {
                    m_vts->ClearProperty(h, (unsigned int)tIdx);
                }
            }
            return;
        }
        if (ContainsHandle(m_appliedActiveHandles, h)) {
            return;
        }
        int bIdx = FindPropertyIndex(h, L"BorderBrush");
        if (bIdx >= 0) {
            if (SetPropByName(h, L"BorderBrush", L"Windows.UI.Xaml.Media.SolidColorBrush", L"#00000000")) {
                AddUnique(m_frameBorderModified, h);
            }
        }
        int tIdx = FindPropertyIndex(h, L"BorderThickness");
        if (tIdx >= 0) {
            if (SetPropByName(h, L"BorderThickness", L"Windows.UI.Xaml.Thickness", L"0")) {
                AddUnique(m_frameThicknessModified, h);
            }
        }
        AddUnique(m_appliedActiveHandles, h);
    }
};

class AutumnTapFactory final : public IClassFactory {
    LONG m_refs = 1;
public:
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == IID_IUnknown || riid == IID_IClassFactory) {
            *ppv = static_cast<IClassFactory*>(this);
            AddRef();
            return S_OK;
        }
        *ppv = nullptr;
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&m_refs); }
    ULONG STDMETHODCALLTYPE Release() override {
        LONG r = InterlockedDecrement(&m_refs);
        if (r == 0) delete this;
        return r;
    }
    HRESULT STDMETHODCALLTYPE CreateInstance(IUnknown* pOuter, REFIID riid, void** ppv) override {
        if (pOuter) return CLASS_E_NOAGGREGATION;
        auto* obj = new (std::nothrow) AutumnTap();
        if (!obj) return E_OUTOFMEMORY;
        HRESULT hr = obj->QueryInterface(riid, ppv);
        obj->Release();
        return hr;
    }
    HRESULT STDMETHODCALLTYPE LockServer(BOOL fLock) override {
        if (fLock) InterlockedIncrement(&g_dllRefs);
        else InterlockedDecrement(&g_dllRefs);
        return S_OK;
    }
};

extern "C" BOOL WINAPI DllMain(HMODULE hMod, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_hModule = hMod;
        DisableThreadLibraryCalls(hMod);
    }
    return TRUE;
}

extern "C" HRESULT __stdcall DllGetClassObject(REFCLSID rclsid, REFIID riid, void** ppv) {
    if (!ppv) return E_POINTER;
    if (rclsid != CLSID_AutumnXamlTap) {
        *ppv = nullptr;
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    auto* f = new (std::nothrow) AutumnTapFactory();
    if (!f) return E_OUTOFMEMORY;
    HRESULT hr = f->QueryInterface(riid, ppv);
    f->Release();
    return hr;
}

extern "C" HRESULT __stdcall DllCanUnloadNow() {
    return g_dllRefs == 0 ? S_OK : S_FALSE;
}

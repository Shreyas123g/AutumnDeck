// AutumnXamlTap v5 — Minimal, non-blocking Windows 11 taskbar background TAP.
// Design goals for 100% Explorer stability on Win11 24H2/25H2/26100+:
//   1. Wait for AdviseVisualTreeChange initial tree walk; if NO Taskbar.TaskbarFrame exists
//      on this XAML thread (e.g. Start/Search/Tooltip/Thumbnail/Explorer tabs), immediately
//      UnadviseVisualTreeChange and detach so non-taskbar UI threads run with ZERO hooks.
//   2. Strictly target ONLY `ScreenEdgeStroke` (under TaskbarFrame -> RootGrid) and
//      `BackgroundFill` / `BackgroundStroke` (under Taskbar.TaskbarBackground). Never
//      touch BackgroundBorder, hover thumbnails, flyouts, Gripper, Grid, Height, or Visibility.
//   3. Mutate ONLY `Opacity` ("0" when active, "1" on restore/detach) using a cached
//      PropertyIndex and coalesced async messages on a single MsgWnd per taskbar thread.
//   4. Zero synchronous disk file logging on Explorer's XAML thread.

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objbase.h>
#include <ocidl.h>
#include <oleauto.h>
#include <xamlOM.h>
#include <initguid.h>
#include <atomic>
#include <vector>

DEFINE_GUID(CLSID_AutumnXamlTap,
    0x9b4b6b71, 0x3f5d, 0x4b48, 0x9b, 0x72, 0x5c, 0x83, 0x12, 0xa0, 0xf0, 0x04);

#define WM_APP_TAP_APPLY    (WM_USER + 77)
#define WM_APP_TAP_DETACH   (WM_USER + 78)
#define WM_APP_TAP_SCHEDULE (WM_USER + 79)
#define WM_APP_TAP_VERSION  (WM_USER + 80)
#define AUTUMN_TAP_PROTO_VER 5
#define TIMER_TAP_COALESCE  1

struct TapSharedConfig {
    UINT32 version;
    UINT32 active;
    UINT32 tint_argb;
    UINT32 border_argb;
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

class AutumnTap final : public IObjectWithSite, public IVisualTreeServiceCallback2 {
    std::atomic<long> m_refs{ 1 };
    IVisualTreeService* m_vts = nullptr;
    IUnknown* m_site = nullptr;
    HWND m_msgWnd = nullptr;

    std::vector<InstanceHandle> m_taskbarFrames;
    std::vector<InstanceHandle> m_rootGrids;
    std::vector<InstanceHandle> m_bgControls;
    std::vector<InstanceHandle> m_bgContainers;
    std::vector<InstanceHandle> m_bgRects;
    std::vector<InstanceHandle> m_hiddenRects;

    int m_opacityPropIdx = -1;
    bool m_inTreeInit = false;
    bool m_applying = false;
    UINT32 m_lastCfgVer = 0;
    TapSharedConfig m_lastCfg{ 0, 1, 0, 0 };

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

        ReadSharedConfig(m_lastCfg);
        EnsureMsgWnd();
        if (m_msgWnd) {
            PostMessageW(m_msgWnd, WM_APP_TAP_APPLY, 0, 0);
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
            bool addedBgRect = false;
            if (IsTaskbarFrameType(element.Name, element.Type)) {
                AddUnique(m_taskbarFrames, element.Handle);
            } else if (ContainsHandle(m_taskbarFrames, relation.Parent)) {
                if (element.Name && wcscmp(element.Name, L"RootGrid") == 0) {
                    AddUnique(m_rootGrids, element.Handle);
                } else if (IsTaskbarBgType(element.Name, element.Type)) {
                    AddUnique(m_bgControls, element.Handle);
                } else if (element.Name && wcscmp(element.Name, L"ScreenEdgeStroke") == 0) {
                    AddUnique(m_bgRects, element.Handle);
                    addedBgRect = true;
                }
            } else if (ContainsHandle(m_rootGrids, relation.Parent)) {
                if (IsTaskbarBgType(element.Name, element.Type)) {
                    AddUnique(m_bgControls, element.Handle);
                } else if (element.Name && wcscmp(element.Name, L"ScreenEdgeStroke") == 0) {
                    AddUnique(m_bgRects, element.Handle);
                    addedBgRect = true;
                }
            } else if (ContainsHandle(m_bgControls, relation.Parent)) {
                if (element.Name && (wcscmp(element.Name, L"BackgroundFill") == 0 ||
                                     wcscmp(element.Name, L"BackgroundStroke") == 0)) {
                    AddUnique(m_bgRects, element.Handle);
                    addedBgRect = true;
                } else {
                    AddUnique(m_bgContainers, element.Handle);
                }
            } else if (ContainsHandle(m_bgContainers, relation.Parent)) {
                if (element.Name && (wcscmp(element.Name, L"BackgroundFill") == 0 ||
                                     wcscmp(element.Name, L"BackgroundStroke") == 0)) {
                    AddUnique(m_bgRects, element.Handle);
                    addedBgRect = true;
                } else if (element.Type && wcsstr(element.Type, L"Grid") != nullptr) {
                    AddUnique(m_bgContainers, element.Handle);
                }
            }

            if (addedBgRect && !m_inTreeInit && m_msgWnd && m_lastCfg.active) {
                PostMessageW(m_msgWnd, WM_APP_TAP_SCHEDULE, 0, 0);
            }
        } else if (mutationType == Remove) {
            RemoveHandle(m_taskbarFrames, element.Handle);
            RemoveHandle(m_rootGrids, element.Handle);
            RemoveHandle(m_bgControls, element.Handle);
            RemoveHandle(m_bgContainers, element.Handle);
            RemoveHandle(m_bgRects, element.Handle);
            RemoveHandle(m_hiddenRects, element.Handle);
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
        // Only react if VisualStateManager changed one of our tracked taskbar background shapes
        // or its TaskbarBackground control (never react to icon hover, tooltips, or Start).
        if (!ContainsHandle(m_bgRects, element) && !ContainsHandle(m_bgControls, element)) {
            return S_OK;
        }
        if (ContainsHandle(m_bgRects, element)) {
            RemoveHandle(m_hiddenRects, element);
        } else {
            m_hiddenRects.clear();
        }
        PostMessageW(m_msgWnd, WM_APP_TAP_SCHEDULE, 0, 0);
        return S_OK;
    }

private:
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
        wc.lpszClassName = L"AutumnTapMsgWndV5";
        RegisterClassExW(&wc);
        m_msgWnd = CreateWindowExW(
            0, L"AutumnTapMsgWndV5", L"AutumnTapCtrlV5",
            0, 0, 0, 0, 0, HWND_MESSAGE, nullptr, wc.hInstance, this);
    }

    void Shutdown() {
        if (m_msgWnd) {
            KillTimer(m_msgWnd, TIMER_TAP_COALESCE);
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
        m_rootGrids.clear();
        m_bgControls.clear();
        m_bgContainers.clear();
        m_bgRects.clear();
        m_hiddenRects.clear();
        m_opacityPropIdx = -1;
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
        if (msg == WM_APP_TAP_APPLY) {
            KillTimer(hwnd, TIMER_TAP_COALESCE);
            TapSharedConfig cfg = self->m_lastCfg;
            if (!ReadSharedConfig(cfg)) {
                cfg.active = (wp != 0) ? 1 : 0;
            }
            if (cfg.version != self->m_lastCfgVer || cfg.active != self->m_lastCfg.active) {
                self->m_hiddenRects.clear();
            }
            self->m_lastCfg = cfg;
            self->m_lastCfgVer = cfg.version;
            self->ApplyOpacityToBgRects(cfg.active != 0);
            return 1;
        }
        if (msg == WM_APP_TAP_SCHEDULE) {
            SetTimer(hwnd, TIMER_TAP_COALESCE, 90, nullptr);
            return 1;
        }
        if (msg == WM_TIMER && wp == TIMER_TAP_COALESCE) {
            KillTimer(hwnd, TIMER_TAP_COALESCE);
            if (self->m_lastCfg.active) {
                self->ApplyOpacityToBgRects(true);
            }
            return 0;
        }
        if (msg == WM_APP_TAP_DETACH) {
            KillTimer(hwnd, TIMER_TAP_COALESCE);
            self->m_lastCfg.active = 0;
            self->m_hiddenRects.clear();
            self->ApplyOpacityToBgRects(false);
            return 1;
        }
        return DefWindowProcW(hwnd, msg, wp, lp);
    }

    int ResolveOpacityPropIndex(InstanceHandle handle) {
        if (m_opacityPropIdx >= 0) return m_opacityPropIdx;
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
            m_opacityPropIdx = found;
        }
        return found;
    }

    void ApplyOpacityToBgRects(bool hide) {
        if (!m_vts || m_applying || m_bgRects.empty()) return;
        m_applying = true;
        auto rects = m_bgRects;
        BSTR bstrType = SysAllocString(L"Windows.Foundation.Double");
        BSTR bstrVal = SysAllocString(hide ? L"0" : L"1");
        if (bstrType && bstrVal) {
            for (size_t i = 0; i < rects.size(); ++i) {
                InstanceHandle h = rects[i];
                if (hide && ContainsHandle(m_hiddenRects, h)) {
                    continue;
                }
                int idx = ResolveOpacityPropIndex(h);
                if (idx < 0) continue;
                InstanceHandle valInst = 0;
                if (SUCCEEDED(m_vts->CreateInstance(bstrType, bstrVal, &valInst)) && valInst) {
                    if (SUCCEEDED(m_vts->SetProperty(h, valInst, (unsigned int)idx))) {
                        if (hide) {
                            AddUnique(m_hiddenRects, h);
                        }
                    }
                }
            }
        }
        if (bstrType) SysFreeString(bstrType);
        if (bstrVal) SysFreeString(bstrVal);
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

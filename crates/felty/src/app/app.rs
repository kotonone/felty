use std::{path::PathBuf, sync::Arc};

use crate::{config::{GlobalConfig, get_global}, util::open};
use super::protocol::{respond, to_custom_protocol_path, to_package_and_path};

use muda::Menu;
use tao::{dpi::LogicalSize, event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoopBuilder}, platform::run_return::EventLoopExtRunReturn, window::{Icon, WindowBuilder}};
use wry::{WebContext, WebViewAttributes, WebViewBuilder};

#[cfg(windows)]
use wry::WebViewBuilderExtWindows;

pub enum FeltyEvents {
    MenuEvent(String),
    Dispatch(Box<dyn FnOnce(&wry::WebView) + Send + 'static>),
}

#[derive(Clone)]
pub struct AppHandle {
    proxy: tao::event_loop::EventLoopProxy<FeltyEvents>,
}

impl AppHandle {
    pub fn dispatch<F>(&self, f: F) -> Result<(), ()>
    where
        F: FnOnce(&wry::WebView) + Send + 'static,
    {
        self.proxy.send_event(FeltyEvents::Dispatch(Box::new(f))).map_err(|_| ())
    }

    pub fn evaluate_script(&self, script: impl Into<String>) -> Result<(), ()> {
        let script = script.into();
        self.dispatch(move |webview| {
            let _ = webview.evaluate_script(&script);
        })
    }
}

pub type ProtocolHookFn = Arc<dyn Fn(http::Request<Vec<u8>>, wry::RequestAsyncResponder) -> Result<(), (http::Request<Vec<u8>>, wry::RequestAsyncResponder)> + Send + Sync>;

pub struct FeltyApp {
    /// アプリケーションの設定
    config: GlobalConfig,
    /// ウィンドウのサイズ
    size: LogicalSize<f64>,
    /// ウィンドウのリサイズを許可するかどうか
    resizable: bool,
    /// ウィンドウの最大化を許可するかどうか
    maximizable: bool,
    /// アプリケーションのアイコン
    icon: Option<Icon>,
    /// アプリケーションのメニュー
    menu: Option<Menu>,
    custom_protocol_hook: Option<ProtocolHookFn>,
    menu_event_hook: Option<Arc<dyn Fn(&str) -> bool + Send + Sync>>,
    before_run_hook: Option<Box<dyn FnOnce()>>,
    setup_hook: Option<Box<dyn FnOnce(AppHandle)>>,
    /// アプリケーションの起動時に最初に読み込む HTML
    start_html: Option<String>,
    /// アプリケーションの起動時に最初に読み込む URL
    start_url: Option<String>,
    /// 内部プロトコルのみにナビゲーションを制限するかどうか
    is_internal_navigation_only: bool,
}

impl FeltyApp {
    pub fn new(config: GlobalConfig) -> Self {
        Self {
            config,
            size: LogicalSize::new(1280.0, 800.0),
            resizable: true,
            maximizable: true,
            icon: None,
            menu: None,
            custom_protocol_hook: None,
            menu_event_hook: None,
            before_run_hook: None,
            setup_hook: None,
            start_html: None,
            start_url: None,
            is_internal_navigation_only: true,
        }
    }

    pub fn on_custom_protocol_request<F>(mut self, f: F) -> Self
    where
        F: Fn(http::Request<Vec<u8>>, wry::RequestAsyncResponder) -> Result<(), (http::Request<Vec<u8>>, wry::RequestAsyncResponder)> + Send + Sync + 'static,
    {
        self.custom_protocol_hook = Some(Arc::new(f));
        self
    }

    pub fn on_menu_event<F>(mut self, f: F) -> Self
    where
        F: Fn(&str) -> bool + Send + Sync + 'static,
    {
        self.menu_event_hook = Some(Arc::new(f));
        self
    }

    pub fn on_before_run<F>(mut self, f: F) -> Self
    where
        F: FnOnce() + 'static,
    {
        self.before_run_hook = Some(Box::new(f));
        self
    }

    pub fn on_setup<F>(mut self, f: F) -> Self
    where
        F: FnOnce(AppHandle) + 'static,
    {
        self.setup_hook = Some(Box::new(f));
        self
    }

    /// ウィンドウのサイズを指定します。
    pub fn with_size(mut self, width: f64, height: f64) -> Self {
        self.size = LogicalSize::new(width, height);
        self
    }

    /// ウィンドウのリサイズを許可するかどうかを指定します。
    pub fn with_resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// ウィンドウの最大化を許可するかどうかを指定します。
    pub fn with_maximizable(mut self, maximizable: bool) -> Self {
        self.maximizable = maximizable;
        self
    }

    /// アプリケーションのアイコンを指定します。
    pub fn with_icon(mut self, icon: Option<Icon>) -> Self {
        self.icon = icon;
        self
    }

    /// アプリケーションのメニューを指定します。
    pub fn with_menu(mut self, menu: Option<Menu>) -> Self {
        self.menu = menu;
        self
    }

    /// アプリケーションの起動時に最初に読み込む HTML を指定します。
    /// start_url より優先されます。start_html および start_url の両方を None にした場合、ランタイムパッケージの index.html が読み込まれます。
    pub fn with_start_html<S: Into<String>>(mut self, html: Option<S>) -> Self {
        self.start_html = html.map(Into::into);
        self
    }

    /// アプリケーションの起動時に最初に読み込む URL を指定します。
    /// start_html および start_url の両方を None にした場合、ランタイムパッケージの index.html が読み込まれます。
    pub fn with_start_url<S: Into<String>>(mut self, url: Option<S>) -> Self {
        self.start_url = url.map(Into::into);
        self
    }

    /// 内部プロトコルのみにナビゲーションを制限するかどうかを指定します。
    pub fn with_internal_navigation_only(mut self, enabled: bool) -> Self {
        self.is_internal_navigation_only = enabled;
        self
    }

    pub fn run(self) {
        if let Some(hook) = self.before_run_hook {
            hook();
        }

        // NOTE: カスタムプロトコルの応答は tokio::spawn で処理するため、ランタイムを起動しておく
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .expect("Failed to create the Tokio runtime");
        let _runtime_guard = runtime.enter();

        let mut event_loop = EventLoopBuilder::<FeltyEvents>::with_user_event().build();

        let proxy = event_loop.create_proxy();
        let app_handle = AppHandle { proxy: proxy.clone() };

        if let Some(hook) = self.setup_hook {
            hook(app_handle);
        }

        if cfg!(target_os = "macos") {
            use muda::MenuEvent;

            #[cfg(target_os = "macos")]
            if let Some(menu) = &self.menu {
                menu.init_for_nsapp();
            }

            let proxy = event_loop.create_proxy();
            MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                let _ = proxy.send_event(FeltyEvents::MenuEvent(event.id.0));
            }));
        }

        let mut context = WebContext::new(Some(PathBuf::from(&self.config.cache_directory)));
        let mut attributes = WebViewAttributes::default();
        attributes.context = Some(&mut context);

        let window = WindowBuilder::new()
            .with_title(&self.config.name)
            .with_visible(false)
            .with_inner_size(self.size)
            .with_resizable(self.resizable)
            .with_maximizable(self.maximizable)
            .with_window_icon(self.icon.clone())
            .build(&event_loop)
            .unwrap();

        #[cfg(target_os = "linux")]
        {
            use gtk::prelude::WidgetExt;
            use tao::platform::unix::WindowExtUnix;

            window.gtk_window().realize();
        }

        let custom_protocol_hook = self.custom_protocol_hook.clone();

        let start_url = self.start_url.clone().unwrap_or_else(|| {
            to_custom_protocol_path(&self.config.runtime_package, "index.html")
        });
        let is_first_page_html = self.start_html.is_some();
        let is_internal_navigation_only = self.is_internal_navigation_only;

        let webview_builder = WebViewBuilder::with_attributes(attributes)
            .with_autoplay(true)
            .with_accept_first_mouse(true)
            .with_incognito(true)
            .with_user_agent(user_agent(self.config.user_agent.as_deref(), &self.config.id, &self.config.version))
            .with_back_forward_navigation_gestures(false)
            .with_clipboard(true)
            .with_hotkeys_zoom(false)
            .with_new_window_req_handler(|_| false)
            .with_download_started_handler(|_, _| false)
            .with_navigation_handler(move |url| {
                // NOTE: 内部プロトコル以外へのナビゲーションが明示的に許可されている場合は、すべてのナビゲーションを許可する
                if !is_internal_navigation_only {
                    return true;
                }
                // NOTE: 最初のページが HTML 文字列の場合、Data URL へのナビゲーションは許可する
                if is_first_page_html && url.starts_with("data:text/html") {
                    return true;
                }

                let global_config = crate::config::get_global();
                to_package_and_path(&url).is_some_and(|(package, path)| {
                    log::debug!("Navigation requested: {}/{}", package, path);
                    package == global_config.runtime_package
                })
            })
            .with_asynchronous_custom_protocol(self.config.internal_protocol.clone(), move |_ctx, request, responder| {
                if let Some(hook) = &custom_protocol_hook {
                    match hook(request, responder) {
                        Ok(()) => return,
                        Err((req, res)) => {
                            tokio::spawn(respond(req, res));
                        }
                    }
                } else {
                    tokio::spawn(respond(request, responder));
                }
            });

        let webview_builder = if let Some(start_html) = self.start_html {
            webview_builder.with_html(&start_html)
        } else {
            webview_builder.with_url(&start_url)
        };
        #[cfg(windows)]
        let webview_builder = webview_builder.with_https_scheme(true);

        let webview = webview_builder.build(&window).unwrap();

        #[cfg(debug_assertions)]
        webview.open_devtools();

        let menu_hook = self.menu_event_hook.clone();
        let website_url = self.config.website_url.clone();
        let release_note_url = self.config.release_note_url.clone();
        let report_url = self.config.report_url.clone();

        let webview_pid = {
            #[cfg(target_os = "windows")] {
                use wry::WebViewExtWindows;

                let mut pid = 0u32;
                unsafe { let _ = webview.controller().CoreWebView2().map(|w| w.BrowserProcessId(&mut pid)); }

                if pid > 0 {
                    Some(pid as i32)
                } else {
                    None
                }
            }
            #[cfg(not(target_os = "windows"))] {
                None::<u32>
            }
        };

        window.set_visible(true);
        event_loop.run_return(move |event, _, control_flow| {
            *control_flow = ControlFlow::Wait;

            match event {
                Event::WindowEvent {
                    event: WindowEvent::CloseRequested,
                    ..
                } => {
                    *control_flow = ControlFlow::Exit;
                },
                Event::UserEvent(user_event) => match user_event {
                    FeltyEvents::Dispatch(f) => {
                        f(&webview);
                    }
                    FeltyEvents::MenuEvent(id) => {
                        let mut continue_default = true;
                        if let Some(hook) = &menu_hook {
                            continue_default = hook(&id);
                        }

                        if continue_default {
                            match &*id {
                                "help.website" => { let _ = open(&website_url); }
                                "help.update-log" => { let _ = open(&release_note_url); }
                                "help.bug-report" => { let _ = open(&report_url); }
                                #[cfg(debug_assertions)]
                                "debug.devtools" => { webview.open_devtools(); }
                                #[cfg(debug_assertions)]
                                "debug.reload-webview" => { let _ = webview.evaluate_script("location.reload()"); }
                                &_ => ()
                            }
                        }
                    }
                },
                _ => ()
            }
        });

        if let Some(pid) = webview_pid {
            window.set_visible(false);

            log::debug!("Waiting for PID {} to exit", pid);
            if let Ok(mut handle) = waitpid_any::WaitHandle::open(pid as i32) {
                let _ = handle.wait();

                log::debug!("Cleaning caches");
                crate::core::process_cleaning(&get_global().cache_directory);
            }
        }
    }
}

/// HTTP ヘッダーとして使える User-Agent を返します。
/// user_agent の設定が有効ならそれを使い、未設定ならアプリ ID とバージョンを使います。
fn user_agent(custom: Option<&str>, id: &str, version: &str) -> String {
    let is_header_safe = |value: &str| !value.is_empty() && value.chars().all(|c| c.is_ascii_graphic() || c == ' ');

    match custom {
        Some(value) if is_header_safe(value) => value.to_owned(),
        Some(value) => {
            log::warn!("Ignoring invalid user_agent: {}", value);
            format!("{}/{}", id, version)
        }
        None => format!("{}/{}", id, version),
    }
}

pub fn run() {
    let config = get_global();
    FeltyApp::new(config.clone()).run();
}

#[cfg(test)]
mod tests {
    use super::user_agent;

    #[test]
    fn user_agent_is_ascii() {
        assert_eq!(user_agent(Some("Example/1.0.0"), "com.example.app", "1.0.0"), "Example/1.0.0");
        assert_eq!(user_agent(None, "com.example.app", "1.0.0"), "com.example.app/1.0.0");
        assert_eq!(
            user_agent(Some("サンプル/1.0.0"), "com.example.app", "1.0.0"),
            "com.example.app/1.0.0"
        );
    }
}

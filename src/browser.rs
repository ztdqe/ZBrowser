use serde::{Deserialize, Serialize};
use crate::{opera, vault, oauth, default_browser};
use base64::{Engine,engine::general_purpose::STANDARD};
use std::{collections::HashSet, cell::{Cell, RefCell}, rc::Rc};
use webview2_com::{WebResourceRequestedEventHandler, take_pwstr, Microsoft::Web::WebView2::Win32::*};
use windows::{core::{PCWSTR,PWSTR,w,Interface},Win32::System::Com::IStream};
use zeroize::Zeroizing;
use std::{fs, path::PathBuf, time::{Duration, Instant}};
use tao::{dpi::LogicalSize, event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy}, window::{Icon, Theme, Window, WindowBuilder, ResizeDirection}};
use url::Url;
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{MemoryUsageLevel, NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder, WebViewExtWindows, WebViewBuilderExtWindows};

const TOP: f64 = 108.0;
const SIDE: f64 = 54.0;
const DRAWER: f64 = 340.0;
const LINK_ROUTING: &str = include_str!("../assets/link-routing.js");
const SEARCH_THEME: &str = include_str!("../assets/search-theme.js");
const SLEEP: Duration = Duration::from_secs(600);
const HOME: &str = "z://newtab";
const UI: &str = include_str!("../assets/shell.html");
const MAX_TABS: usize = 100;
const MAX_HISTORY: usize = 10000;

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Entry { pub title: String, pub url: String, #[serde(default)] pub folder: String, #[serde(default)] pub visited: u64, #[serde(default)] pub pinned: bool }
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct AdSettings { enabled: bool, exceptions: Vec<String> }
impl Default for AdSettings { fn default()->Self { Self{enabled:true,exceptions:Vec::new()} } }
fn default_shortcuts()->Vec<Entry>{[("YouTube","https://www.youtube.com/"),("Roblox","https://www.roblox.com/"),("GitHub","https://github.com/"),("Google","https://www.google.com/")].iter().map(|(title,url)|Entry{title:title.to_string(),url:url.to_string(),folder:String::new(),visited:0,pinned:false}).collect()}
fn default_sidebar()->Vec<String>{["quick","bookmarks","history","ads","chat","private","lock_browser","donate","settings"].iter().map(|s|s.to_string()).collect()}
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Profile { bookmarks: Vec<Entry>, history: Vec<Entry>, auto_sleep: bool, open_tabs: Vec<Entry>, shortcuts: Vec<Entry>, sidebar: Vec<String>, sidebar_hidden: bool, ad: AdSettings, tab_sounds: bool, auto_translate_sites: Vec<String>, theme: String, startup_animation: bool, password_save: bool, closed: Vec<Entry>, site_theme: String, #[serde(default)] theme_revision: u8, startup_minimized: bool, restore_session: bool, site_exceptions: Vec<String>, #[serde(default)] site_forced: Vec<String>, animations: String, display_name: String, avatar: String, provider: String, sound_pack: String, sound_volume: u8, #[serde(default)] sound_revision: u8, zoom: std::collections::HashMap<String,f64>, #[serde(default)] download_dir: String, ask_download: bool, downloads: Vec<DownloadRecord>, #[serde(default)] google_email: String, #[serde(default)] sidebar_revision: u8 }
impl Default for Profile {fn default()->Self{Self{bookmarks:Vec::new(),history:Vec::new(),auto_sleep:false,open_tabs:Vec::new(),shortcuts:default_shortcuts(),sidebar:default_sidebar(),sidebar_hidden:false,ad:AdSettings::default(),tab_sounds:true,auto_translate_sites:Vec::new(),theme:"dark".into(),startup_animation:true,password_save:true,closed:Vec::new(),site_theme:"dark".into(),theme_revision:2,startup_minimized:false,restore_session:true,site_exceptions:Vec::new(),site_forced:Vec::new(),animations:"full".into(),display_name:String::new(),avatar:String::new(),provider:String::new(),sound_pack:"ceramic".into(),sound_volume:65,sound_revision:1,zoom:Default::default(),download_dir:String::new(),ask_download:false,downloads:Vec::new(),google_email:String::new(),sidebar_revision:0}}}
fn now_ms()->u64{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64}
// Native WebView2 preference is independent of Chromium's optional auto-dark paint mode.
#[derive(Clone,PartialEq,Eq)]
struct ThemePolicy { theme:String, force:String, exceptions:Vec<String>, forced:Vec<String> }
impl ThemePolicy {
    fn from_profile(p:&Profile)->Self{Self{theme:p.theme.clone(),force:p.site_theme.clone(),exceptions:p.site_exceptions.clone(),forced:p.site_forced.clone()}}
    fn dark(&self)->bool{theme_is_dark(&self.theme)}
    fn force_for(&self,url:&str)->bool{let h=host(url);self.dark()&&web_url(url)&&!self.exceptions.contains(&h)&&(self.forced.contains(&h)||(self.force=="dark"&&!native_theme_site(url)))}
}
// These sites already have a dark UI; forcing Chromium paint inversion on top
// of it can make dark text/icons or transparent regions unreadable.
fn native_theme_site(url:&str)->bool{
    let h=host(url);let within=|d:&str|h==d||h.ends_with(&format!(".{d}"));
    (h=="www.roblox.com"||h=="roblox.com")||within("youtube.com")||within("chatgpt.com")||
    (h.starts_with("www.google.")&&Url::parse(url).map(|u|u.path()=="/search").unwrap_or(false))
}
fn theme_is_dark(theme:&str)->bool{
    if theme=="light" {return false} if theme!="system" {return true}
    // Windows AppsUseLightTheme (not the taskbar/system theme). Default to light if absent.
    #[link(name="advapi32")]extern "system"{fn RegGetValueW(hkey:isize,subkey:*const u16,value:*const u16,flags:u32,kind:*mut u32,data:*mut std::ffi::c_void,size:*mut u32)->i32;}
    let key=wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");let name=wide("AppsUseLightTheme");let mut value=1u32;let mut size=4u32;
    unsafe{let result=RegGetValueW(0x80000001u32 as i32 as isize,key.as_ptr(),name.as_ptr(),0x10,std::ptr::null_mut(),(&mut value as *mut u32).cast(),&mut size);result==0&&value==0}
}
fn theme_background(theme:&str)->(u8,u8,u8,u8){if theme_is_dark(theme){(16,16,16,255)}else{(255,255,255,255)}}
fn configure_view(v:&WebView, theme:&str, passwords:bool){
    let mode=match theme{"light"=>COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,"system"=>COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,_=>COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK};
    let _=v.set_background_color(theme_background(theme));
    unsafe{if let Ok(w)=v.webview().cast::<ICoreWebView2_13>(){if let Ok(p)=w.Profile(){if let Err(e)=p.SetPreferredColorScheme(mode){eprintln!("WebView2 preferred theme: {e}");}}}
    if let Ok(settings)=v.webview().Settings(){if let Ok(p)=settings.cast::<ICoreWebView2Settings4>(){let _=p.SetIsPasswordAutosaveEnabled(passwords);}}}
}
fn cdp_theme(web:&ICoreWebView2, method:&str, params:&str){
    let method_w=wide(method);let params_w=wide(params);let name=method.to_string();
    let handler=webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move|result,_|{if let Err(e)=result{eprintln!("Chromium theme {name}: {e}");}Ok(())}));
    if let Err(e)=unsafe{web.CallDevToolsProtocolMethod(PCWSTR(method_w.as_ptr()),PCWSTR(params_w.as_ptr()),&handler)}{eprintln!("Chromium theme {method}: {e}");}
}
fn apply_page_theme(web:&ICoreWebView2,p:&ThemePolicy,url:&str){
    // The paint mode is explicit and optional. Native CSS media preference remains independent.
    cdp_theme(web,"Emulation.setAutoDarkModeOverride",if p.force_for(url){r#"{"enabled":true}"#}else{r#"{"enabled":false}"#});
    let media=if p.dark(){r#"{"features":[{"name":"prefers-color-scheme","value":"dark"}]}"#}else{r#"{"features":[{"name":"prefers-color-scheme","value":"light"}]}"#};
    cdp_theme(web,"Emulation.setEmulatedMedia",media);
}
fn attach_page_theme(v:&WebView,policy:Rc<RefCell<ThemePolicy>>,url:&str){
    let web=v.webview();apply_page_theme(&web,&policy.borrow(),url);
    // Re-evaluate the per-site exception before the new document, including redirects.
    let handler=webview2_com::NavigationStartingEventHandler::create(Box::new(move|sender,args|{if let (Some(web),Some(args))=(sender,args){unsafe{let mut uri=PWSTR::null();if args.Uri(&mut uri).is_ok(){let u=take_pwstr(uri);apply_page_theme(&web,&policy.borrow(),&u);}}}Ok(())}));
    let mut token=0i64;let _=unsafe{web.add_NavigationStarting(&handler,&mut token)};
}
fn host(url:&str)->String{Url::parse(url).ok().and_then(|u|u.host_str().map(|h|h.to_ascii_lowercase())).unwrap_or_default()}
fn allowed_ad(a:&AdSettings,h:&str)->bool{a.enabled&&!a.exceptions.iter().any(|e|h==e||h.ends_with(&format!(".{e}")))}
const AD_HOSTS:&[&str]=&["doubleclick.net","googlesyndication.com","googleadservices.com","adnxs.com","rubiconproject.com","pubmatic.com","openx.net","criteo.com","criteo.net","adsrvr.org","taboola.com","outbrain.com","advertising.com","smartadserver.com","adform.net"];
fn attach_ad_filter(view:&WebView, settings:Rc<RefCell<AdSettings>>, site:Rc<RefCell<String>>, blocked:Rc<Cell<u64>>)->windows::core::Result<()> {
    let web=view.webview();let env=view.environment();
    unsafe {
        for domain in AD_HOSTS { for pattern in [format!("*://{domain}/*"),format!("*://*.{domain}/*")] {let wide:Vec<u16>=pattern.encode_utf16().chain(Some(0)).collect();web.AddWebResourceRequestedFilter(PCWSTR(wide.as_ptr()),COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;} }
        let handler=WebResourceRequestedEventHandler::create(Box::new(move |_,args| {
            let Some(args)=args else{return Ok(())};
            if !allowed_ad(&settings.borrow(),&site.borrow()){return Ok(())}
            // Never intercept top-level documents, only requests to known ad networks.
            let mut context=COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;args.ResourceContext(&mut context)?;
            if context==COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT{return Ok(())}
            let mut uri=PWSTR::null();args.Request()?.Uri(&mut uri)?;let url=take_pwstr(uri);let h=host(&url);
            if !AD_HOSTS.iter().any(|d|h==*d||h.ends_with(&format!(".{d}"))){return Ok(())}
            let response=env.CreateWebResourceResponse(None::<&IStream>,204,w!("No Content"),w!("Cache-Control: no-store\r\n"))?;
            args.SetResponse(&response)?;blocked.set(blocked.get().saturating_add(1));Ok(())
        }));
        let mut token=0i64;web.add_WebResourceRequested(&handler,&mut token)?;
    }Ok(())
}


#[derive(Clone,Serialize,Deserialize)]
struct DownloadRecord { id:u64, path:String, received:i64, total:i64, state:String, speed:f64, #[serde(skip)] source:String }
struct ActiveDownload { record:DownloadRecord, op:ICoreWebView2DownloadOperation, updated:Instant, last_progress:Instant }
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn attach_downloads(view:&WebView, live:Rc<RefCell<Vec<ActiveDownload>>>, settings:Rc<RefCell<(String,bool)>>, proxy:EventLoopProxy<Msg>)->windows::core::Result<()> {
    let w=view.webview().cast::<ICoreWebView2_4>()?;
    let handler=webview2_com::DownloadStartingEventHandler::create(Box::new(move |_,args|{let Some(args)=args else{return Ok(())};unsafe{
        let op=args.DownloadOperation()?;let mut path=PWSTR::null();args.ResultFilePath(&mut path)?;let mut target=PathBuf::from(take_pwstr(path));let (dir,ask)=settings.borrow().clone();
        let mut uri=PWSTR::null();let source=if op.Uri(&mut uri).is_ok(){take_pwstr(uri)}else{String::new()};
        if target.extension().and_then(|v|v.to_str()).map(|v|v.eq_ignore_ascii_case("crx")).unwrap_or(false) || crate::extensions::store_download(&source){
            args.SetHandled(true)?;args.SetCancel(true)?;
            let id=crate::extensions::download_id(&source,&target).unwrap_or_default();let _=proxy.send_event(Msg::CrxRequest(id));return Ok(())
        }
        // The custom manager owns the presentation, WebView2 owns the transfer and security checks.
        if !crate::extensions::dangerous(&target){args.SetHandled(true)?;}
        if !dir.is_empty(){if let Some(n)=target.file_name(){let folder=PathBuf::from(dir);if folder.is_dir(){target=folder.join(n);}}}
        if ask {let def=args.GetDeferral()?;let name=target.file_name().unwrap_or_default().to_string_lossy().into_owned();let mut dialog=rfd::FileDialog::new().set_file_name(&name);if let Some(parent)=target.parent(){dialog=dialog.set_directory(parent);}let pick=dialog.save_file();if let Some(p)=pick{target=p;}else{let _=args.SetCancel(true);let _=def.Complete();return Ok(())}let result=args.SetResultFilePath(PCWSTR(wide(&target.to_string_lossy()).as_ptr()));let _=def.Complete();result?;}else if !target.as_os_str().is_empty(){let original=target.clone();let stem=original.file_stem().unwrap_or_default().to_string_lossy();let ext=original.extension().map(|x|format!(".{}",x.to_string_lossy())).unwrap_or_default();let mut n=1;while target.exists()||live.borrow().iter().any(|d|d.record.path==target.to_string_lossy().as_ref()){target=original.with_file_name(format!("{stem} ({n}){ext}"));n+=1;if n>10000{args.SetCancel(true)?;return Ok(())}}args.SetResultFilePath(PCWSTR(wide(&target.to_string_lossy()).as_ptr()))?;}
        let id=now_ms().max(live.borrow().iter().map(|d|d.record.id.saturating_add(1)).max().unwrap_or(0));let mut total=0;let _=op.TotalBytesToReceive(&mut total);
        live.borrow_mut().push(ActiveDownload{record:DownloadRecord{id,path:target.to_string_lossy().into_owned(),received:0,total,state:"loading".into(),speed:0.0,source},op,updated:Instant::now(),last_progress:Instant::now()});let _=proxy.send_event(Msg::DownloadStarted(id));
        // Do not disable WebView2's own security/download dialog.
        Ok(())
    }}));let mut token=0;unsafe{w.add_DownloadStarting(&handler,&mut token)}
}
fn attach_accelerators(view:&WebView,proxy:EventLoopProxy<Msg>){
    let controller=view.controller();let handler=webview2_com::AcceleratorKeyPressedEventHandler::create(Box::new(move|_,args|{let Some(a)=args else{return Ok(())};unsafe{
        let mut kind=COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;let mut key=0u32;a.KeyEventKind(&mut kind)?;a.VirtualKey(&mut key)?;
        if kind!=COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN{return Ok(())}
        #[link(name="user32")]extern "system"{fn GetAsyncKeyState(key:i32)->i16;}
        if GetAsyncKeyState(0x11)<0&&GetAsyncKeyState(0x12)>=0 {let shift=GetAsyncKeyState(0x10)<0;let action=match(key,shift){(0x54,true)=>"restore",(0x30,false)=>"zoom_reset",(0x4a,false)=>"open_downloads",_=>""};if !action.is_empty(){a.SetHandled(true)?;let _=proxy.send_event(Msg::Ui(serde_json::json!({"action":action}).to_string()));}}
        Ok(())
    }}));let mut token=0;let _=unsafe{controller.add_AcceleratorKeyPressed(&handler,&mut token)};
}

#[derive(Deserialize)]
struct Command { action: String, #[serde(default)] value: String, #[serde(default)] id: u64 }
#[derive(Debug)]
enum Msg { Ui(String), Loaded(u64, u64, String), Title(u64, u64, String), Popup(String, bool), Link(u64,u64,String,bool,String), Language(u64,u64,String,String), OAuth(Result<(String,String,String,String),String>), ExtensionChanged(String), DownloadChanged, DownloadStarted(u64), CrxRequest(String), CrxReady(Result<crate::extensions::Package,String>) }
struct Tab { opener: Option<u64>, id: u64, url: String, title: String, view: Option<WebView>, used: Instant, pinned: bool, generation: u64, muted: bool, audible: bool }
#[derive(Serialize)]
struct TabUi { id: u64, title: String, url: String, sleeping: bool, pinned: bool, muted: bool, audible: bool }
struct Browser {
    tabs: Vec<Tab>, active: u64, next: u64, shell: WebView, context: WebContext, _shell_context: WebContext, extension_view: Option<WebView>, extensions: Rc<RefCell<Vec<ICoreWebView2BrowserExtension>>>, downloads_live: Rc<RefCell<Vec<ActiveDownload>>>, download_settings: Rc<RefCell<(String,bool)>>, consent: Option<(u64,String,String,windows_future::IAsyncOperation<windows::Security::Credentials::UI::UserConsentVerificationResult>)>,
    profile: Profile, file: PathBuf, window: Window, proxy: EventLoopProxy<Msg>, panel: String, theme_policy:Rc<RefCell<ThemePolicy>>,
    autostart_registered: bool, status: String, focused: bool, dirty: bool, private: bool, chat: Option<WebView>, chat_open: bool, ad_settings: Rc<RefCell<AdSettings>>, blocked: Rc<Cell<u64>>, ad_errors: bool, last_private: Option<Instant>, translated: HashSet<(u64,String)>, last_restore: Option<Instant>, secondary: bool, oauth_busy: bool, locked: bool, lock_enabled: bool, last_unlock: Option<Instant>, download_notice: Option<(u64,Instant)>, overlay_rects: Vec<[i32;4]>, zoom_notice: Option<Instant>, pending_transfer: Option<(u64,PathBuf,Instant)>, installing: bool, exit_after_transfer: bool, modal_open: bool,
}
pub(crate) fn web_url(s: &str) -> bool { Url::parse(s).map(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some()).unwrap_or(false) }
fn address(s: &str) -> Option<String> {
    let s = s.trim(); if s.is_empty() || s.len() > 8192 { return None; }
    if s == HOME || s == "about:blank" { return Some(HOME.into()); }
    if web_url(s) { return Some(s.into()); }
    if s.contains("://") { return None; }
    if !s.chars().any(char::is_whitespace) && (s.contains('.') || s.starts_with("localhost")) {
        let candidate = format!("{}://{s}", if s.starts_with("localhost") || s.starts_with("127.0.0.1") {"http"} else {"https"});
        if web_url(&candidate) { return Some(candidate); }
    }
    let mut u = Url::parse("https://www.google.com/search").ok()?; u.query_pairs_mut().append_pair("q", s).append_pair("udm","14"); Some(u.to_string())
}
fn translation_url(s:&str,automatic:bool)->Option<String>{
    let source=Url::parse(s).ok()?;let h=source.host_str()?;
    if !web_url(s)||!source.username().is_empty()||source.password().is_some()||h=="translate.google.com"||h.ends_with(".translate.goog")||h=="translate.goog"||h=="localhost"||!h.contains('.')||h.parse::<std::net::IpAddr>().is_ok(){return None;}
    if automatic&&(source.query().is_some()||source.fragment().is_some()){return None;}
    let mut target=Url::parse("https://translate.google.com/translate").ok()?;target.query_pairs_mut().append_pair("sl","auto").append_pair("tl","ru").append_pair("u",s);Some(target.to_string())
}
fn bounds(window: &Window, chrome: bool, whole: bool) -> Rect {
    let size = window.inner_size(); let top = (TOP * window.scale_factor()).round() as u32;
    let (y, h) = if whole { (0, size.height) } else if chrome { (0, top.min(size.height)) } else { (top.min(size.height), size.height.saturating_sub(top)) };
    Rect { position: PhysicalPosition::new(0, y as i32).into(), size: PhysicalSize::new(size.width.max(1), h.max(1)).into() }
}
fn content_bounds(window:&Window,left:f64,right:f64)->Rect{
    let size=window.inner_size();let scale=window.scale_factor();let x=(left*scale).round() as u32;let r=(right*scale).round() as u32;let y=(TOP*scale).round() as u32;
    Rect{position:PhysicalPosition::new(x as i32,y as i32).into(),size:PhysicalSize::new(size.width.saturating_sub(x+r).max(1),size.height.saturating_sub(y).max(1)).into()}
}
fn chat_bounds(window:&Window)->Rect{
    let size=window.inner_size();let scale=window.scale_factor();let w=((size.width as f64/scale)*0.43).clamp(300.0,480.0);let left=(size.width as f64/scale-w).max(0.0);content_bounds(window,left,0.0)
}
impl Browser {


    fn request_vault_reveal(&mut self,id:u64){
        if self.private||self.panel!="passwords"||self.consent.is_some(){return}
        let entry=match vault::list(&self.vault_path()).ok().and_then(|v|v.into_iter().find(|e|e.id==id)){Some(e)=>e,None=>{self.status="Запись не найдена".into();return}};
        use windows::{core::HSTRING,Win32::{Foundation::HWND,System::WinRT::{RoGetActivationFactory,IUserConsentVerifierInterop}}};
        use windows::Security::Credentials::UI::UserConsentVerificationResult;
        #[link(name="user32")]extern "system"{fn GetAncestor(hwnd:isize,flags:u32)->isize;}
        let result=unsafe{RoGetActivationFactory::<IUserConsentVerifierInterop>(&HSTRING::from("Windows.Security.Credentials.UI.UserConsentVerifier")).and_then(|f|f.RequestVerificationForWindowAsync::<windows_future::IAsyncOperation<UserConsentVerificationResult>>(HWND(GetAncestor(self.shell.hwnd().0 as isize,2) as *mut std::ffi::c_void),&HSTRING::from("Подтверди просмотр пароля Z Browser")))};
        match result{Ok(op)=>{self.consent=Some((id,entry.origin,entry.username,op));self.status="Подтверди действие в Windows Hello".into();},Err(_)=>self.status="Просмотр недоступен: нужен поддерживаемый Windows Hello (Windows 11)".into()}
    }
    fn poll_vault_consent(&mut self){
        use windows::Security::Credentials::UI::UserConsentVerificationResult;
        let ready=self.consent.as_ref().map(|(_,_,_,op)|op.Status().map(|s|s!=windows_future::AsyncStatus::Started).unwrap_or(true)).unwrap_or(false);if !ready{return}
        let Some((id,origin,user,op))=self.consent.take()else{return};
        if self.private||self.panel!="passwords"{return}
        if op.GetResults().ok()!=Some(UserConsentVerificationResult::Verified){self.status="Подтверждение не получено".into();self.sync();return}
        match vault::get_confirmed(&self.vault_path(),id,&origin,&user){Ok(login)=>{let value=Zeroizing::new(serde_json::to_string(&login.password).unwrap_or_default());let js=Zeroizing::new(format!("window.revealVault && window.revealVault({id},{});",value.as_str()));let _=self.shell.evaluate_script(js.as_str());},Err(e)=>{self.status=e;self.sync();}}
    }

    fn poll_zoom(&mut self){let t=&self.tabs[self.index()];if let Some(v)=&t.view{let mut z=1.0; if unsafe{v.controller().ZoomFactor(&mut z)}.is_ok()&&z.is_finite()&&(0.25..=5.0).contains(&z){let h=host(&t.url);if !h.is_empty()&&(self.profile.zoom.get(&h).copied().unwrap_or(1.0)-z).abs()>0.001{self.profile.zoom.insert(h,z);self.dirty=true;self.save();self.show_zoom(z);}}}}
    fn show_zoom(&mut self,z:f64){self.zoom_notice=Some(Instant::now());let _=self.shell.evaluate_script(&format!("window.showZoom && window.showZoom({});",(z*100.0).round() as i32));}
    fn download_list(&self)->Vec<DownloadRecord>{let mut a:Vec<_>=self.downloads_live.borrow().iter().map(|d|d.record.clone()).collect();a.extend(self.profile.downloads.iter().cloned());a.sort_by(|x,y|y.id.cmp(&x.id));a}
    fn poll_downloads(&mut self){let mut finished=Vec::new();let mut changed=false;{
        let mut live=self.downloads_live.borrow_mut();for d in live.iter_mut(){unsafe{
            let mut bytes=0;let mut total=0;let mut state=COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
            if d.op.State(&mut state).is_err(){d.record.state="failed".into();finished.push(d.record.clone());continue}
            let _=d.op.BytesReceived(&mut bytes);let _=d.op.TotalBytesToReceive(&mut total);
            let mut path=PWSTR::null();if d.op.ResultFilePath(&mut path).is_ok(){let p=take_pwstr(path);if !p.is_empty(){d.record.path=p;}}
            let secs=d.updated.elapsed().as_secs_f64().max(0.01);d.record.speed=((bytes-d.record.received).max(0) as f64)/secs;
            if bytes>d.record.received{d.last_progress=Instant::now();}d.record.received=bytes.max(0);d.record.total=total;d.updated=Instant::now();
            if d.record.state=="cancelled"{finished.push(d.record.clone());}
            else if state==COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED{d.record.state="complete".into();finished.push(d.record.clone());}
            else if state==COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED{let mut reason=COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE;let _=d.op.InterruptReason(&mut reason);
                if reason==COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED && d.record.state=="paused"{d.record.speed=0.0;}
                else{d.record.state=if reason==COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED{"cancelled"}else{"failed"}.into();finished.push(d.record.clone());}
            }else if d.record.state!="paused"{d.record.state="loading".into();if d.last_progress.elapsed()>Duration::from_secs(90){let _=d.op.Cancel();d.record.state="failed".into();finished.push(d.record.clone());}}
            changed=true;}}
        live.retain(|d|!finished.iter().any(|r|r.id==d.record.id));}
        if !finished.is_empty(){let notice=finished.iter().max_by_key(|r|r.id).map(|r|r.id);self.profile.downloads.extend(finished);self.profile.downloads.sort_by(|x,y|y.id.cmp(&x.id));self.profile.downloads.truncate(500);self.dirty=true;self.save();if let Some(id)=notice{self.show_download_notice(id);}}
        if changed{let n=self.downloads_live.borrow().iter().filter(|d|d.record.state=="loading").count();if self.panel=="downloads"{let data=serde_json::json!({"records":self.download_list(),"count":n});let _=self.shell.evaluate_script(&format!("window.updateDownloads && window.updateDownloads({data})"));}else{let _=self.shell.evaluate_script(&format!("window.updateDownloadCount && window.updateDownloadCount({n})"));}}
    }
    fn download_action(&mut self,id:u64,action:&str){
        if matches!(action,"pause"|"resume"|"cancel"){let mut live=self.downloads_live.borrow_mut();if let Some(d)=live.iter_mut().find(|d|d.record.id==id){let res=unsafe{match action{"pause"=>d.op.Pause(),"resume"=>d.op.Resume(),_=>d.op.Cancel()}};if res.is_ok(){d.record.state=if action=="pause"{"paused"}else if action=="resume"{"loading"}else{"cancelled"}.into();d.last_progress=Instant::now();}else{self.status="Действие недоступно".into();}}return}
        if action=="remove"{self.profile.downloads.retain(|d|d.id!=id);self.dirty=true;return}
        if action=="retry"{if let Some(rec)=self.profile.downloads.iter().find(|d|d.id==id&&matches!(d.state.as_str(),"failed"|"cancelled")){let url=rec.source.clone();if web_url(&url){self.add(url);}else{self.status="Повтори скачивание на исходном сайте".into();}}return}
        if action=="folder"||action=="open"{if let Some(rec)=self.download_list().into_iter().find(|x|x.id==id&&x.state=="complete"){let path=PathBuf::from(rec.path);let target=if action=="folder"{path.parent().map(PathBuf::from)}else{Some(path)};if let Some(p)=target.filter(|x|x.exists()){
            if action=="open"&&crate::extensions::dangerous(&p)&&!self.confirm_native("Открытие потенциально опасного файла",&format!("Этот файл может запускать код. Открывать только если доверяешь источнику:\n{}",p.display())){return}
            #[link(name="shell32")]extern "system"{fn ShellExecuteW(hwnd:isize,op:*const u16,file:*const u16,params:*const u16,dir:*const u16,show:i32)->isize;}unsafe{let r=ShellExecuteW(self.parent_hwnd(),wide("open").as_ptr(),wide(&p.to_string_lossy()).as_ptr(),std::ptr::null(),std::ptr::null(),1);if r<=32{self.status="Не удалось открыть файл".into();}}}else{self.status="Файл не найден".into();}}}
    }
    fn parent_hwnd(&self)->isize{#[link(name="user32")]extern "system"{fn GetAncestor(hwnd:isize,flags:u32)->isize;}unsafe{GetAncestor(self.shell.hwnd().0 as isize,2)}}
    fn confirm_native(&self,title:&str,text:&str)->bool{#[link(name="user32")]extern "system"{fn MessageBoxW(hwnd:isize,text:*const u16,caption:*const u16,flags:u32)->i32;}unsafe{MessageBoxW(self.parent_hwnd(),wide(text).as_ptr(),wide(title).as_ptr(),0x00000004|0x00000030|0x00000100|0x00010000)==6}}
    fn crx_request(&mut self,id:String){if self.private||self.locked{return}if !crate::extensions::valid_id(&id){self.status="CRX не установлен: открой страницу расширения в Chrome Web Store и нажми кнопку установки Z".into();self.notify();return}if self.installing{return}self.installing=true;self.status="Проверка расширения…".into();self.notify();let proxy=self.proxy.clone();let root=self.root().join("Extensions");std::thread::spawn(move||{let _=proxy.send_event(Msg::CrxReady(crate::extensions::fetch(&root,&id)));});}
    fn crx_ready(&mut self,result:Result<crate::extensions::Package,String>){self.installing=false;match result{Err(e)=>{self.status=e;self.notify();},Ok(package)=>{if self.locked||self.private||!self.confirm_native("Установить расширение?",&format!("{} — версия {}\n\nРазрешения и доступ к сайтам:\n{}\n\nУстанавливай только если доверяешь разработчику.",package.name,package.version,package.permissions)){let _=fs::remove_dir_all(&package.folder);self.status="Установка отменена".into();self.notify();return}self.install_folder(package.folder);}}}
    fn notify(&self){let _=self.shell.evaluate_script(&format!("window.zToast && window.zToast({});",serde_json::json!(self.status)));}
    fn extension_profile(&mut self)->Option<ICoreWebView2Profile7>{
        if self.private{return None}
        if self.extension_view.is_none(){match WebViewBuilder::new_with_web_context(&mut self.context).with_browser_extensions_enabled(true).with_visible(false).with_focused(false).with_url("about:blank").with_bounds(bounds(&self.window,false,false)).build_as_child(&self.window){Ok(v)=>self.extension_view=Some(v),Err(e)=>{self.status=format!("Расширения: {e}");return None}}}
        let result=unsafe{self.extension_view.as_ref()?.webview().cast::<ICoreWebView2_13>().and_then(|w|w.Profile()).and_then(|p|p.cast::<ICoreWebView2Profile7>())};match result{Ok(p)=>Some(p),Err(e)=>{self.status=format!("Обнови WebView2: {e}");None}}
    }
    fn extension_list(&self)->Vec<serde_json::Value>{let mut result=Vec::new();for e in self.extensions.borrow().iter(){unsafe{let mut id=PWSTR::null();let mut name=PWSTR::null();let mut enabled=Default::default();if e.Id(&mut id).is_ok()&&e.Name(&mut name).is_ok()&&e.IsEnabled(&mut enabled).is_ok(){result.push(serde_json::json!({"id":take_pwstr(id),"name":take_pwstr(name),"enabled":enabled.as_bool()}));}}}result}
    fn refresh_extensions(&mut self){let Some(profile)=self.extension_profile()else{return};let entries=self.extensions.clone();let proxy=self.proxy.clone();let h=webview2_com::ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move|result,list|{let mut a=entries.borrow_mut();a.clear();if result.is_ok(){if let Some(list)=list{unsafe{let mut n=0;list.Count(&mut n)?;for i in 0..n{if let Ok(e)=list.GetValueAtIndex(i){a.push(e);}}}}}let _=proxy.send_event(Msg::DownloadChanged);Ok(())}));if let Err(e)=unsafe{profile.GetBrowserExtensions(&h)}{self.status=format!("Расширения: {e}");}}
    fn extension_install(&mut self){let Some(folder)=rfd::FileDialog::new().set_title("Папка доверенного распакованного расширения").pick_folder()else{return};if !folder.join("manifest.json").is_file(){self.status="В папке нет manifest.json".into();return}self.install_folder(folder);}
    fn install_folder(&mut self,folder:PathBuf){let Some(profile)=self.extension_profile()else{self.notify();return};let proxy=self.proxy.clone();let h=webview2_com::ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move|result,_|{let _=proxy.send_event(Msg::ExtensionChanged(if result.is_ok(){"Расширение установлено".into()}else{format!("Ошибка расширения: {result:?}")}));Ok(())}));if let Err(e)=unsafe{profile.AddBrowserExtension(PCWSTR(wide(&folder.to_string_lossy()).as_ptr()),&h)}{self.status=format!("Расширения: {e}");}}
    fn extension_action(&mut self,id:&str,remove:bool){let entries=self.extensions.borrow();let found=entries.iter().find(|e|unsafe{let mut value=PWSTR::null();e.Id(&mut value).is_ok()&&take_pwstr(value)==id});if let Some(e)=found{let p=self.proxy.clone();unsafe{let result=if remove{let h=webview2_com::BrowserExtensionRemoveCompletedHandler::create(Box::new(move|r|{let _=p.send_event(Msg::ExtensionChanged(if r.is_ok(){"Расширение удалено".into()}else{"Ошибка удаления".into()}));Ok(())}));e.Remove(&h)}else{let mut enabled=Default::default();let _=e.IsEnabled(&mut enabled);let h=webview2_com::BrowserExtensionEnableCompletedHandler::create(Box::new(move|r|{let _=p.send_event(Msg::ExtensionChanged(if r.is_ok(){"Состояние расширения изменено".into()}else{"Ошибка переключения".into()}));Ok(())}));e.Enable(!enabled.as_bool(),&h)};if let Err(e)=result{self.status=e.to_string();}}}}

    fn launch_private(&mut self){if self.last_private.map(|t|t.elapsed()<Duration::from_secs(1)).unwrap_or(false){return;}self.last_private=Some(Instant::now());match std::env::current_exe().and_then(|p|std::process::Command::new(p).arg("--incognito").spawn()){Ok(_)=>{},Err(e)=>self.status=format!("Не удалось открыть инкогнито: {e}")}}
    fn toggle_chat(&mut self){
        if self.chat_open{self.chat_open=false;return;}
        if self.chat.is_none(){
            let b=WebViewBuilder::new_with_web_context(&mut self.context).with_browser_extensions_enabled(!self.private).with_incognito(self.private).with_bounds(chat_bounds(&self.window)).with_visible(false).with_focused(false).with_background_color(theme_background(&self.profile.theme)).with_url("about:blank").with_navigation_handler(|u|web_url(&u)||u=="about:blank");
            match b.build_as_child(&self.window){Ok(v)=>{configure_view(&v,&self.profile.theme,!self.private&&self.profile.password_save);attach_page_theme(&v,self.theme_policy.clone(),"https://chatgpt.com/");let _=v.load_url("https://chatgpt.com/");let _=attach_downloads(&v,self.downloads_live.clone(),self.download_settings.clone(),self.proxy.clone());attach_accelerators(&v,self.proxy.clone());self.chat=Some(v)},Err(e)=>{self.status=format!("ChatGPT: {e}");return;}}
        }
        self.chat_open=true;
    }
    fn update_ads(&mut self){*self.ad_settings.borrow_mut()=self.profile.ad.clone();let i=self.index();if let Some(v)=&self.tabs[i].view{let _=v.reload();}self.dirty=true;}
    fn drawer(&self)->bool{matches!(self.panel.as_str(),"history"|"bookmarks"|"quick"|"ads"|"downloads")}

    fn root(&self)->&std::path::Path{self.file.parent().unwrap_or(std::path::Path::new("."))}
    fn lock_path(&self)->PathBuf{self.file.with_file_name("browser-lock.json")}
    fn update_lock_state(&mut self){let (enabled,locked)=crate::lock::state(&self.lock_path());let changed=self.locked!=locked||self.lock_enabled!=enabled;self.lock_enabled=enabled;self.locked=locked;if changed{if locked{self.panel.clear();self.consent=None;self.download_notice=None;self.overlay_rects.clear();self.modal_open=false;}self.refresh();}}
    fn play_tab_sound(&self, opening:bool) {
        if !self.locked&&self.profile.tab_sounds {crate::sounds::play(&self.profile.sound_pack,opening,self.profile.sound_volume,self.root());}
    }
    fn notice_record(&self)->Option<DownloadRecord>{self.download_notice.and_then(|(id,_)|self.download_list().into_iter().find(|d|d.id==id))}
    fn show_download_notice(&mut self,id:u64){if !self.locked{self.download_notice=Some((id,Instant::now()));self.refresh();}}
    fn update_notice(&mut self){if self.locked{return}if let Some((id,since))=self.download_notice{let rec=self.notice_record();if rec.is_none()||since.elapsed()>Duration::from_secs(8)&&rec.as_ref().map(|r|!matches!(r.state.as_str(),"loading"|"paused")).unwrap_or(true){self.download_notice=None;self.refresh();}else{let _=self.shell.evaluate_script(&format!("window.renderDownloadNotice && window.renderDownloadNotice({});",serde_json::json!(rec)));let _=id;}}}

    fn poll_audio(&mut self){
        let mut changed=false;
        for t in &mut self.tabs {
            let audible=t.view.as_ref().and_then(|v|v.webview().cast::<ICoreWebView2_8>().ok()).and_then(|audio|{let mut b=Default::default();unsafe{audio.IsDocumentPlayingAudio(&mut b).ok()?;}Some(b.as_bool())}).unwrap_or(false);
            if audible!=t.audible{t.audible=audible;changed=true;}
        }
        if changed{let data=serde_json::json!(self.tabs.iter().map(|t|(t.id,t.audible,t.muted)).collect::<Vec<_>>());let _=self.shell.evaluate_script(&format!("window.updateAudio && window.updateAudio({data});"));}
    }
    fn mute(&mut self,id:u64){
        if let Some(t)=self.tabs.iter_mut().find(|t|t.id==id){
            let next=!t.muted;
            if let Some(v)=&t.view{match v.webview().cast::<ICoreWebView2_8>().and_then(|a|unsafe{a.SetIsMuted(next)}){Ok(())=>{},Err(e)=>{self.status=format!("Не удалось изменить звук: {e}");return;}}}
            t.muted=next;
        }
    }
    fn index(&self) -> usize { self.tabs.iter().position(|t| t.id == self.active).unwrap_or(0) }
    fn save(&mut self) {
        if self.private || self.secondary || !self.dirty { return; }
        self.profile.open_tabs=self.tabs.iter().filter(|t|web_url(&t.url)).map(|t|Entry{title:t.title.clone(),url:t.url.clone(),folder:String::new(),visited:0,pinned:t.pinned}).collect();
        if let Ok(data) = serde_json::to_vec_pretty(&self.profile) {
            let tmp = self.file.with_extension("tmp");
            // On Windows rename can replace a regular file. Preserve old file on failure.
            if fs::write(&tmp, data).is_ok() && fs::rename(&tmp, &self.file).is_ok() { self.dirty = false; }
        }
    }
    fn sync(&self) {
        if self.locked{let _=self.shell.evaluate_script(&format!("window.setBrowserLock && window.setBrowserLock(true,{});",serde_json::json!(self.status)));return}
        let _=self.shell.evaluate_script("window.setBrowserLock && window.setBrowserLock(false,'');");
        let tabs: Vec<_> = self.tabs.iter().map(|t| TabUi { id:t.id, title:t.title.clone(), url:t.url.clone(), sleeping:t.view.is_none() && t.url != HOME, pinned:t.pinned, muted:t.muted, audible:t.audible }).collect();
        let t = &self.tabs[self.index()];
        let (back, forward) = t.view.as_ref().map(|v| (v.can_go_back().unwrap_or(false), v.can_go_forward().unwrap_or(false))).unwrap_or((false,false));
        let (password_count,logins,vault_error)=if !self.private && self.panel=="passwords" {match vault::info(&self.vault_path(),&t.url){Ok((n,l))=>(n,l,String::new()),Err(e)=>(0,Vec::new(),e)}}else{(0,Vec::new(),String::new())};
        let entries=if !self.private&&self.panel=="passwords"{vault::list(&self.vault_path()).unwrap_or_default()}else{Vec::new()};
        let (google,_yandex)=oauth::available(&self.file.with_file_name("oauth.json"));
        let data = serde_json::json!({"vaultEntries":entries,"siteTheme":self.profile.site_theme,"siteExcluded":self.profile.site_exceptions.contains(&host(&t.url)),"siteForced":self.theme_policy.borrow().force_for(&t.url),"siteThemeHost":host(&t.url),"animations":self.profile.animations,"displayName":self.profile.display_name,"avatar":self.profile.avatar,"provider":self.profile.provider,"googleOAuth":google,"yandexOAuth":false,"oauthBusy":self.oauth_busy,"secondary":self.secondary,"tabs":tabs,"active":self.active,"panel":self.panel,"status":self.status,"autoSleep":self.profile.auto_sleep,"theme":self.profile.theme,"startupAnimation":self.profile.startup_animation,"autostartRegistered":self.autostart_registered,"startupMinimized":self.profile.startup_minimized,"restoreSession":self.profile.restore_session,"passwordSave":self.profile.password_save,"closed":if self.panel=="history" {self.profile.closed.as_slice()}else{&[]},"history":if self.panel=="history" {self.profile.history.as_slice()}else{&[]},"bookmarks":if self.panel=="bookmarks"||self.panel=="settings" {self.profile.bookmarks.as_slice()}else{&[]},"passwordCount":password_count,"logins":logins,"vaultError":vault_error,"back":back,"forward":forward,"live":self.tabs.iter().filter(|t|t.view.is_some()).count(),"starred":self.profile.bookmarks.iter().any(|e|e.url==t.url),"shortcuts":self.profile.shortcuts,"sidebar":self.profile.sidebar,"sidebarHidden":self.profile.sidebar_hidden,"private":self.private,"chatOpen":self.chat_open,"adEnabled":self.profile.ad.enabled,"adSite":allowed_ad(&self.profile.ad,&host(&t.url)),"adHost":host(&t.url),"blocked":self.blocked.get(),"adError":self.ad_errors,"tabSounds":self.profile.tab_sounds,"soundPack":self.profile.sound_pack,"soundVolume":self.profile.sound_volume,"userSoundOpen":crate::sounds::user_ready(self.root(),true),"userSoundClose":crate::sounds::user_ready(self.root(),false),"lockEnabled":self.lock_enabled,"downloadNotice":self.notice_record(),"downloadDir":self.profile.download_dir,"askDownload":self.profile.ask_download,"downloads":if self.panel=="downloads" {self.download_list()}else{Vec::new()},"extensions":if self.panel=="settings" {self.extension_list()}else{Vec::new()},"downloadCount":self.downloads_live.borrow().iter().filter(|d|d.record.state=="loading").count(),"googleEmail":self.profile.google_email,"autoTranslate":self.profile.auto_translate_sites.contains(&host(&t.url))});
        let _ = self.shell.evaluate_script(&format!("window.renderZ && window.renderZ({});", data));
    }
    fn is_foreground(&self)->bool{
        #[link(name="user32")]extern "system"{fn GetForegroundWindow()->isize;fn GetAncestor(hwnd:isize,flags:u32)->isize;}
        unsafe{GetForegroundWindow()==GetAncestor(self.shell.hwnd().0 as isize,2)}
    }
    fn layout(&self) {
        let active=&self.tabs[self.index()];let drawer=self.drawer();let page=active.view.is_some();
        let left=if self.profile.sidebar_hidden{0.0}else{SIDE};
        let right=if self.chat_open{(self.window.inner_size().width as f64/self.window.scale_factor()*0.43).clamp(300.0,480.0)}else{0.0};
        // The local shell occupies the whole parent. Native remote surfaces occupy disjoint rectangles above it.
        let _=self.shell.set_bounds(bounds(&self.window,true,true));
        for t in &self.tabs{if let Some(v)=&t.view{let visible=!self.locked&&page&&t.id==self.active;if visible{let _=v.set_bounds(content_bounds(&self.window,left,right));}let _=v.set_visible(visible);#[link(name="user32")]extern "system"{fn EnableWindow(h:isize,enable:i32)->i32;}unsafe{EnableWindow(v.hwnd().0 as isize,if self.modal_open{0}else{1});}}}
        if let Some(v)=&self.chat{let _=v.set_bounds(chat_bounds(&self.window));let _=v.set_visible(self.chat_open&&!self.locked);#[link(name="user32")]extern "system"{fn EnableWindow(h:isize,enable:i32)->i32;}unsafe{EnableWindow(v.hwnd().0 as isize,if self.modal_open{0}else{1});}}
        self.clip_shell(!self.locked&&page && (self.panel.is_empty()||drawer),drawer,left,right);
    }
    fn clip_shell(&self,page:bool,drawer:bool,left:f64,right:f64){
        #[link(name="user32")]extern "system"{fn SetWindowRgn(hwnd:isize,rgn:isize,redraw:i32)->i32;fn SetWindowPos(hwnd:isize,after:isize,x:i32,y:i32,cx:i32,cy:i32,flags:u32)->i32;}
        #[link(name="gdi32")]extern "system"{fn CreateRectRgn(l:i32,t:i32,r:i32,b:i32)->isize;fn CombineRgn(dest:isize,a:isize,b:isize,mode:i32)->i32;fn DeleteObject(obj:isize)->i32;}
        let hwnd=self.shell.hwnd().0 as isize;let size=self.window.inner_size();let scale=self.window.scale_factor();let w=size.width as i32;let h=size.height as i32;let px=|n:f64|(n*scale).round() as i32;
        unsafe {
            if !self.locked&&(page||self.chat_open) {
                // The shell remains full-sized, but only visible UI regions occlude the remote view.
                let top=px(TOP).min(h);let rgn=CreateRectRgn(0,0,w,if page{top}else{h});
                if rgn!=0 {
                    if page {let side=CreateRectRgn(0,top,px(left+if drawer{DRAWER}else{0.0}).min(w),h);if side!=0{CombineRgn(rgn,rgn,side,2);DeleteObject(side);}}
                    else if self.chat_open {let hole=CreateRectRgn((w-px(right)).max(0),top,w,h);if hole!=0{CombineRgn(rgn,rgn,hole,4);DeleteObject(hole);}}
                    for [x,y,r,b] in &self.overlay_rects{let q=CreateRectRgn(px(*x as f64).max(0),px(*y as f64).max(0),px(*r as f64).min(w),px(*b as f64).min(h));if q!=0{CombineRgn(rgn,rgn,q,2);DeleteObject(q);}}
                    if self.download_notice.is_some(){let popup=CreateRectRgn((w-px(372.0)).max(0),px(TOP+4.0),w-px(12.0),px(TOP+214.0).min(h));if popup!=0{CombineRgn(rgn,rgn,popup,2);DeleteObject(popup);}}
                    if SetWindowRgn(hwnd,rgn,1)==0{DeleteObject(rgn);}
                }
            }else{SetWindowRgn(hwnd,0,1);}
            SetWindowPos(hwnd,0,0,0,0,0,0x0013);
        }
    }
    fn memory(&self) {
        for t in &self.tabs {
            if let Some(v) = &t.view {
                let _ = v.set_memory_usage_level(if self.focused && t.id == self.active { MemoryUsageLevel::Normal } else { MemoryUsageLevel::Low });
            }
        }
    }
    fn refresh(&self) { self.layout(); self.memory(); self.sync(); }
    fn create_view(&mut self, i: usize) -> Result<(), wry::Error> {
        if self.tabs[i].url == HOME || self.tabs[i].view.is_some() { return Ok(()); }
        let id = self.tabs[i].id;
        self.tabs[i].generation += 1;
        let generation = self.tabs[i].generation;
        let u = self.tabs[i].url.clone();
        let p = self.proxy.clone(); let p2 = p.clone(); let p3 = p.clone();let link_proxy=p.clone();
        let site=Rc::new(RefCell::new(host(&u)));let nav_site=site.clone();
        let view = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_bounds(bounds(&self.window,false,false))
            .with_visible(false).with_focused(false).with_background_color(theme_background(&self.profile.theme))
            .with_browser_extensions_enabled(!self.private).with_incognito(self.private).with_hotkeys_zoom(true).with_url("about:blank")
            .with_initialization_script(SEARCH_THEME)
            .with_initialization_script(LINK_ROUTING)
            .with_ipc_handler(move|req|{let body=req.body();if body.len()>8192{return}if let Ok((mode,url,request))=serde_json::from_str::<(String,String,String)>(body){if matches!(mode.as_str(),"window"|"background")&&web_url(&url)&&request.len()<=64&&request.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'){let _=link_proxy.send_event(Msg::Link(id,generation,url,mode=="background",request));}}})
            .with_navigation_handler(move |u| {let ok=web_url(&u)||u=="about:blank";if ok&&web_url(&u){*nav_site.borrow_mut()=host(&u);}ok})
            .with_new_window_req_handler(move |u, _| { if web_url(&u) { let _ = p3.send_event(Msg::Popup(u, false)); } NewWindowResponse::Deny })
            .with_on_page_load_handler(move |event, url| { if matches!(event, PageLoadEvent::Finished) { let _ = p.send_event(Msg::Loaded(id,generation,url)); } })
            .with_document_title_changed_handler(move |title| { let _ = p2.send_event(Msg::Title(id,generation,title)); })
            .build_as_child(&self.window)?;
        configure_view(&view,&self.profile.theme,!self.private&&self.profile.password_save);
        attach_page_theme(&view,self.theme_policy.clone(),&u);
        let _=attach_downloads(&view,self.downloads_live.clone(),self.download_settings.clone(),self.proxy.clone());
        attach_accelerators(&view,self.proxy.clone());
        if attach_ad_filter(&view,self.ad_settings.clone(),site,self.blocked.clone()).is_err(){self.ad_errors=true;}
        if self.tabs[i].muted {if let Ok(a)=view.webview().cast::<ICoreWebView2_8>(){let _=unsafe{a.SetIsMuted(true)};}}
        view.load_url(&u)?;
        if let Some(z)=self.profile.zoom.get(&host(&u)){let _=unsafe{view.controller().SetZoomFactor(*z)};}
        self.tabs[i].view = Some(view);
        Ok(())
    }
    fn wake(&mut self) { let i=self.index(); if let Err(e)=self.create_view(i) { self.status=format!("Ошибка WebView2: {e}"); } }
    fn add(&mut self, url: String) {
        if self.tabs.len() >= MAX_TABS { self.status = "Достигнут лимит 100 вкладок".into(); return; }
        let i=self.index(); self.tabs[i].used=Instant::now();
        let id=self.next; self.next+=1;
        self.tabs.push(Tab {opener:None,id,url,title:"Новая вкладка".into(),view:None,used:Instant::now(),pinned:false,generation:0,muted:false,audible:false});
        self.active=id; self.panel.clear(); self.wake(); self.play_tab_sound(true);
    }
    fn add_background(&mut self,url:String){
        if self.tabs.len()>=MAX_TABS{return}let id=self.next;self.next+=1;
        let opener=self.active;
        // Insert after the active tab and its contiguous background children.
        // Closing/reordering a child does not affect the selected tab ID.
        let mut at=self.index()+1;
        while at<self.tabs.len()&&self.tabs[at].opener==Some(opener){at+=1;}
        let title=host(&url);self.tabs.insert(at,Tab{opener:Some(opener),id,url,title,view:None,used:Instant::now(),pinned:false,generation:0,muted:false,audible:false});
        self.play_tab_sound(true);
    }
    fn restore(&mut self,index:usize){if self.last_restore.map(|t|t.elapsed()<Duration::from_millis(220)).unwrap_or(false){return}if self.tabs.len()>=MAX_TABS||index>=self.profile.closed.len(){return}self.last_restore=Some(Instant::now());let e=self.profile.closed.remove(index);let pos=e.folder.parse::<usize>().ok();self.add(e.url);let i=self.index();self.tabs[i].pinned=e.pinned;self.tabs[i].title=e.title;if let Some(pos)=pos{let tab=self.tabs.remove(i);let at=pos.min(self.tabs.len());self.tabs.insert(at,tab);}self.dirty=true;}
    fn apply_theme(&self){
        std::env::set_var("WEBVIEW2_DEFAULT_BACKGROUND_COLOR",if theme_is_dark(&self.profile.theme){"FF101010"}else{"FFFFFFFF"});
        *self.theme_policy.borrow_mut()=ThemePolicy::from_profile(&self.profile);
        let policy=self.theme_policy.borrow();
        configure_view(&self.shell,&self.profile.theme,false);
        for t in &self.tabs{if let Some(v)=&t.view{configure_view(v,&self.profile.theme,!self.private&&self.profile.password_save);let url=v.url().unwrap_or_else(|_|t.url.clone());apply_page_theme(&v.webview(),&policy,&url);}}
        if let Some(v)=&self.chat{configure_view(v,&self.profile.theme,!self.private&&self.profile.password_save);let url=v.url().unwrap_or_else(|_|"https://chatgpt.com/".into());apply_page_theme(&v.webview(),&policy,&url);}
    }
    fn acknowledge_link(&self,id:u64,generation:u64,request:&str){
        if let Some(v)=self.tabs.iter().find(|t|t.id==id&&t.generation==generation).and_then(|t|t.view.as_ref()){
            let _=v.evaluate_script(&format!("window.zLinkAck && window.zLinkAck({});",serde_json::json!(request)));
        }
    }
    fn open_link(&mut self,id:u64,generation:u64,url:String,background:bool,request:String){
        // Tao's focus event can refer to the parent rather than the focused WebView.
        // Check the actual foreground HWND instead; never silently cancel a click in JS.
        if self.locked||self.modal_open||!self.is_foreground()||id!=self.active||!self.tabs.iter().any(|t|t.id==id&&t.generation==generation&&t.view.is_some())||!web_url(&url){return}
        if background{
            if self.tabs.len()>=MAX_TABS{self.status="Достигнут лимит вкладок".into();self.notify();self.acknowledge_link(id,generation,&request);return}
            self.add_background(url);self.acknowledge_link(id,generation,&request);self.dirty=true;self.save();self.refresh();return
        }
        let mut args=vec!["--new-window".to_owned(),url.clone()];if self.private{args.push("--incognito".into());}
        match std::env::current_exe().and_then(|p|std::process::Command::new(p).args(args).spawn()){
            Ok(child)=>{#[link(name="user32")]extern "system"{fn AllowSetForegroundWindow(pid:u32)->i32;}unsafe{AllowSetForegroundWindow(child.id());}self.acknowledge_link(id,generation,&request);},
            Err(_)=>{self.acknowledge_link(id,generation,&request);self.navigate(&url);self.status="Новое окно недоступно: ссылка открыта в текущей вкладке".into();self.dirty=true;self.save();self.refresh();self.notify();}
        }
    }
    fn select(&mut self, id:u64) {
        if !self.tabs.iter().any(|t|t.id==id) {return;}
        let i=self.index(); self.tabs[i].used=Instant::now(); self.active=id;
        let i=self.index(); self.tabs[i].used=Instant::now(); self.panel.clear(); self.wake();
    }
    fn try_transfer(&mut self,id:u64)->bool{
        if self.private||self.locked||self.pending_transfer.is_some(){return false}
        let Some(pid)=crate::transfer::target(self.parent_hwnd())else{return false};
        let Some(t)=self.tabs.iter().find(|t|t.id==id)else{return false};
        if let Ok(ack)=crate::transfer::send(self.root(),pid,&t.url,&t.title,t.pinned,t.muted){self.pending_transfer=Some((id,ack,Instant::now()));return true}
        self.status="Не удалось передать вкладку".into();self.notify();true
    }
    fn poll_transfer(&mut self){
        if !self.private&&!self.locked&&self.tabs.len()<MAX_TABS{for item in crate::transfer::receive(self.root()).into_iter().take(MAX_TABS-self.tabs.len()){
            if item.url==HOME||web_url(&item.url){self.add(item.url);let i=self.index();self.tabs[i].title=item.title;self.tabs[i].pinned=item.pinned;if item.muted&&!self.tabs[i].muted{let id=self.tabs[i].id;self.mute(id);}self.dirty=true;self.save();self.refresh();crate::transfer::ack(self.root(),&item.token);self.window.set_visible(true);crate::transfer::foreground(self.parent_hwnd());}
        }}
        if let Some((id,ack,start))=&self.pending_transfer{if ack.exists(){let id=*id;let _=fs::remove_file(ack);self.pending_transfer=None;let was_web=self.tabs.iter().find(|t|t.id==id).map(|t|web_url(&t.url)).unwrap_or(false);let last=self.tabs.len()==1;self.close(id);if was_web&&!self.profile.closed.is_empty(){self.profile.closed.remove(0);}if last&&self.secondary&&self.downloads_live.borrow().is_empty()&&!self.chat_open{self.exit_after_transfer=true;}self.dirty=true;self.save();self.refresh();}else if start.elapsed()>Duration::from_secs(5){self.pending_transfer=None;self.status="Окно не приняло вкладку. Она осталась здесь.".into();self.notify();}}
    }
    fn close(&mut self,id:u64) {
        if let Some(i)=self.tabs.iter().position(|t|t.id==id) {
            let t=self.tabs.remove(i); if web_url(&t.url){self.profile.closed.insert(0,Entry{title:t.title,url:t.url,folder:i.to_string(),visited:now_ms(),pinned:t.pinned});self.profile.closed.truncate(50);} self.translated.retain(|(tab,_)|*tab!=id); self.play_tab_sound(false);
            if self.tabs.is_empty() { let id=self.next; self.next+=1; self.tabs.push(Tab{opener:None,id,url:HOME.into(),title:"Новая вкладка".into(),view:None,used:Instant::now(),pinned:false,generation:0,muted:false,audible:false}); self.active=id; }
            else if self.active==id { self.active=self.tabs[i.min(self.tabs.len()-1)].id; }
            self.panel.clear(); self.wake();
        }
    }
    fn navigate(&mut self, s:&str) {
        let Some(u)=address(s) else { self.status="Поддерживаются только HTTP и HTTPS".into(); return; };
        self.panel.clear(); let i=self.index(); if let Some(v)=&self.tabs[i].view{let z=self.profile.zoom.get(&host(&u)).copied().unwrap_or(1.0);let _=unsafe{v.controller().SetZoomFactor(z)};} self.tabs[i].url=u.clone(); self.tabs[i].used=Instant::now();
        if u==HOME { self.tabs[i].view.take(); self.tabs[i].audible=false; self.tabs[i].title="Новая вкладка".into(); }
        else if let Some(v)=&self.tabs[i].view { if let Err(e)=v.load_url(&u) { self.status=e.to_string(); } }
        else { self.tabs[i].title=u; self.wake(); }
    }
    fn discard(&mut self, all:bool) {
        let mut n=0;
        for t in &mut self.tabs {
            if self.downloads_live.borrow().is_empty() && t.id!=self.active && !t.pinned && !t.audible && t.view.is_some() && (all || t.used.elapsed()>=SLEEP) {
                if let Some(v)=&t.view { if let Ok(u)=v.url() { if web_url(&u) {t.url=u;} } }
                t.view.take(); n+=1;
            }
        }
        if n>0 { self.status=format!("Выгружено вкладок: {n}"); self.refresh(); }
        else if all { self.status="Нет фоновых вкладок для выгрузки".into(); }
    }
    fn vault_path(&self)->PathBuf{self.file.with_file_name("passwords.dpapi")}
    fn import_tabs(&mut self, entries:Vec<Entry>)->(usize,usize){
        let mut seen:HashSet<String>=self.tabs.iter().map(|t|t.url.clone()).collect();let(mut added,mut skipped)=(0,0);
        for e in entries {if self.tabs.len()>=MAX_TABS||!web_url(&e.url)||!seen.insert(e.url.clone()){skipped+=1;continue}
            let id=self.next;self.next+=1;self.tabs.push(Tab{opener:None,id,url:e.url.clone(),title:if e.title.is_empty(){e.url}else{e.title},view:None,used:Instant::now(),pinned:false,generation:0,muted:false,audible:false});added+=1;
        }self.dirty=true;(added,skipped)
    }
    fn import_opera(&mut self, request:&str, manual:bool){
        let (browser,selection)=request.split_once('|').unwrap_or(("opera_gx",request));
        let root=if manual{rfd::FileDialog::new().set_title("Выбери папку профиля браузера").pick_folder()}else{opera::default_profile(browser)};
        let Some(root)=root else{self.status=if manual{"Импорт отменён".into()}else{"Профиль браузера не найден; выбери папку вручную".into()};return};
        let root=match opera::profile_path(&root){Ok(p)=>p,Err(e)=>{self.status=e;return}};
        let selection:Vec<&str>=selection.split(',').collect();let mut result=Vec::new();
        if selection.contains(&"bookmarks"){match opera::bookmarks(&root){Ok(entries)=>{let mut seen:HashSet<_>=self.profile.bookmarks.iter().map(|e|(e.url.clone(),e.folder.clone())).collect();let before=self.profile.bookmarks.len();self.profile.bookmarks.extend(entries.into_iter().filter(|e|seen.insert((e.url.clone(),e.folder.clone()))));result.push(format!("Закладки: +{}",self.profile.bookmarks.len()-before));},Err(e)=>result.push(format!("Закладки: {e}"))}}
        if selection.contains(&"history"){match opera::history(&root){Ok(entries)=>{let mut seen:HashSet<_>=self.profile.history.iter().map(|e|e.url.clone()).collect();let before=self.profile.history.len();self.profile.history.extend(entries.into_iter().filter(|e|seen.insert(e.url.clone())));self.profile.history.sort_by(|a,b|b.visited.cmp(&a.visited));self.profile.history.truncate(MAX_HISTORY);result.push(format!("История: +{}",self.profile.history.len().saturating_sub(before)));},Err(e)=>result.push(format!("История: {e}"))}}
        if selection.contains(&"tabs"){match opera::tabs(&root){Ok(entries)=>{let(a,b)=self.import_tabs(entries);result.push(format!("Вкладки: +{a}, пропущено {b}. Если не все найдены, используй папку закладок."));},Err(e)=>result.push(format!("Вкладки: {e}. Используй папку закладок."))}}
        self.status=if result.is_empty(){"Выбери данные для импорта".into()}else{result.join(" · ")};self.dirty=true;
    }
    fn import_passwords(&mut self){
        let Some(path)=rfd::FileDialog::new().set_title("Выбери CSV, экспортированный из браузера").add_filter("CSV",&["csv"]).pick_file()else{self.status="Импорт отменён".into();return};
        self.status=match vault::import_csv(&self.vault_path(),&path){Ok((a,u,s))=>format!("Пароли: добавлено {a}, обновлено {u}, пропущено {s}. Удали исходный CSV после проверки."),Err(e)=>e};
    }
    fn fill_password(&mut self,id:u64){
        let i=self.index();
        let Some(view)=self.tabs[i].view.as_ref()else{self.status="Сначала открой сайт".into();return};
        let Ok(url)=view.url()else{self.status="Не удалось определить сайт".into();return};
        let login=match vault::get(&self.vault_path(),id,&url){Ok(e)=>e,Err(e)=>{self.status=e;return}};
        let data=Zeroizing::new(serde_json::to_string(&login).unwrap_or_default());
        let js=Zeroizing::new(format!(r#"(()=>{{const c={};if(location.origin!==c.origin||location.protocol!=='https:')return;const visible=e=>!e.disabled&&!e.readOnly&&e.getClientRects().length>0;const fields=[...document.querySelectorAll('input[type=password]')].filter(e=>visible(e)&&e.autocomplete!=='new-password');if(fields.length!==1)return;const p=fields[0];if(p.form&&new URL(p.form.action||location.href,location.href).origin!==c.origin)return;const scope=p.form||document;const users=[...scope.querySelectorAll('input[autocomplete=username],input[type=email],input[type=text],input:not([type])')].filter(visible);const u=users.find(e=>e.autocomplete==='username')||users.find(e=>e.type==='email')||users[0];const set=(e,v)=>{{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,v);e.dispatchEvent(new Event('input',{{bubbles:true}}));e.dispatchEvent(new Event('change',{{bubbles:true}}));}};if(u&&c.username)set(u,c.username);set(p,c.password);}})()"#,data.as_str()));
        self.panel.clear();self.layout();
        self.status=match self.tabs[i].view.as_ref().map(|v|v.evaluate_script(&js)){Some(Ok(()))=>"Запрос заполнения отправлен. Проверь форму; вход автоматически не выполняется.".into(),_=>"Не удалось выполнить заполнение".into()};
    }
    fn command(&mut self, c:Command) {
        self.update_lock_state();
        self.status.clear();
        if self.locked {
            if c.action=="unlock_browser" {
                if self.last_unlock.map(|t|t.elapsed()<Duration::from_millis(1200)).unwrap_or(false){self.status="Подожди секунду перед повтором".into();self.sync();return}
                self.last_unlock=Some(Instant::now());let password=Zeroizing::new(c.value);match crate::lock::unlock(&self.lock_path(),password.as_str()){Ok(())=>self.update_lock_state(),Err(e)=>{self.status=e;self.sync();}};
            }else if c.action=="window_min"{self.window.set_minimized(true);}else if c.action=="ready"{self.refresh();}
            return;
        }
        if self.private && (c.action.starts_with("import_")||matches!(c.action.as_str(),"bookmark"|"remove_bookmark"|"fill_password"|"clear_passwords"|"vault_remove"|"vault_add"|"profile_name"|"profile_avatar"|"profile_logout"|"profile_settings"|"oauth"|"oauth_config"|"extension_install"|"extension_toggle"|"extension_remove"|"extension_refresh"|"vault_edit"|"vault_reveal"|"default_browser")||(c.action=="panel"&&c.value=="passwords")){self.status="Недоступно в инкогнито".into();self.refresh();return;}
        match c.action.as_str() {
            "ui_modal"=>{self.modal_open=c.value=="true";self.layout();return},
            "ui_overlay"=>{if let Ok(rects)=serde_json::from_str::<Vec<[i32;4]>>(&c.value){self.overlay_rects=rects.into_iter().filter(|r|r[2]>r[0]&&r[3]>r[1]&&r.iter().all(|v|(-100..=20000).contains(v))).take(8).collect();self.layout();}return},
            "extension_store"=>{let url=self.tabs[self.index()].url.clone();if let Some(id)=crate::extensions::store_page_id(&url){self.crx_request(id)}else{self.status="Открой страницу расширения в Chrome Web Store".into();self.notify();}return},
            "incognito"=>self.launch_private(),
            "profile_settings"=>{self.chat_open=false;self.panel="settings".into();},
            "autostart"=>{if !self.private&&!self.secondary&&matches!(c.value.as_str(),"true"|"false"){
                match crate::autostart::set(c.value=="true"){Ok(())=>{self.autostart_registered=c.value=="true";self.status=if self.autostart_registered{"Автозагрузка включена".into()}else{"Автозагрузка отключена".into()};},Err(e)=>{self.autostart_registered=crate::autostart::registered();self.status=e;}}
            }},
            "startup_minimized"=>{if !self.private&&!self.secondary{self.profile.startup_minimized=c.value=="true";self.dirty=true;}},
            "restore_session"=>{if !self.private&&!self.secondary{self.profile.restore_session=c.value=="true";self.dirty=true;}},
            "default_browser"=>{self.status=match default_browser::register_and_open(){Ok(())=>"Выбери Z Browser в параметрах Windows для HTTP и HTTPS".into(),Err(e)=>e};},
            "profile_name"=>{self.profile.display_name=c.value.trim().chars().filter(|x|!x.is_control()).take(64).collect();self.dirty=true;},
            "profile_avatar"=>{if let Some(p)=rfd::FileDialog::new().add_filter("Изображения",&["png","jpg","jpeg","webp"]).pick_file(){if let Ok(meta)=fs::metadata(&p){if meta.len()<=8388608{if let Ok(data)=fs::read(&p){let mime=if data.starts_with(b"\x89PNG\r\n\x1a\n"){"image/png"}else if data.starts_with(&[255,216,255]){"image/jpeg"}else if data.starts_with(b"RIFF")&&data.get(8..12)==Some(&b"WEBP"[..]){"image/webp"}else{""};if !mime.is_empty(){match crate::avatar::normalize(&data){Ok(a)=>{self.profile.avatar=a;self.dirty=true;},Err(e)=>self.status=e}}else{self.status="Неизвестный формат изображения".into();}}}else{self.status="Аватар должен быть меньше 8 МБ".into();}}}},
            "profile_logout"=>{self.profile.google_email.clear();self.profile.provider.clear();self.profile.avatar.clear();self.profile.display_name.clear();self.dirty=true;},
            "oauth_config"=>{if let Some(p)=rfd::FileDialog::new().add_filter("Google OAuth JSON",&["json"]).pick_file(){self.status=match oauth::import_google(&p,&self.file.with_file_name("oauth.json")){Ok(())=>"Google OAuth настроен".into(),Err(e)=>e};}},
            "oauth"=>{if !self.oauth_busy&&matches!(c.value.as_str(),"google"){let path=self.file.with_file_name("oauth.json");let provider=c.value;let proxy=self.proxy.clone();self.oauth_busy=true;std::thread::spawn(move||{let _=proxy.send_event(Msg::OAuth(oauth::sign_in(&path,&provider)));});}},
            "animations"=>{if matches!(c.value.as_str(),"off"|"minimal"|"full"){self.profile.animations=c.value;self.dirty=true;}},
            "site_theme"=>{if matches!(c.value.as_str(),"off"|"dark"|"system"){self.profile.site_theme=c.value;self.apply_theme();self.dirty=true;}},
            "site_exclude"=>{let url=self.tabs[self.index()].url.clone();let h=host(&url);if web_url(&url)&&!h.is_empty(){let was_forced=self.theme_policy.borrow().force_for(&url);self.profile.site_exceptions.retain(|v|v!=&h);self.profile.site_forced.retain(|v|v!=&h);if was_forced{self.profile.site_exceptions.push(h)}else{self.profile.site_forced.push(h)}self.apply_theme();self.dirty=true;}},
            "reorder"=>{if let Ok(target)=c.value.parse::<u64>(){if let (Some(a),Some(b))=(self.tabs.iter().position(|t|t.id==c.id),self.tabs.iter().position(|t|t.id==target)){let tab=self.tabs.remove(a);self.tabs.insert(b,tab);self.dirty=true;}}},
            "detach"=>{if self.try_transfer(c.id)||crate::transfer::over_topbar(self.parent_hwnd()){return}if let Some(t)=self.tabs.iter().find(|t|t.id==c.id){let url=t.url.clone();let mut args=vec!["--new-window".to_owned(),url];if self.private{args.push("--incognito".into());}match std::env::current_exe().and_then(|p|std::process::Command::new(p).args(args).spawn()){Ok(child)=>{#[link(name="user32")]extern "system"{fn AllowSetForegroundWindow(pid:u32)->i32;}unsafe{AllowSetForegroundWindow(child.id());}self.close(c.id);self.dirty=true;},Err(e)=>self.status=e.to_string()}}},
            "vault_remove"=>{self.status=match vault::remove(&self.vault_path(),c.id){Ok(())=>"Запись удалена".into(),Err(e)=>e};},
            "vault_reveal"=>self.request_vault_reveal(c.id),
            "vault_edit"=>{if let Ok(v)=serde_json::from_str::<[String;3]>(&c.value){self.status=match vault::edit(&self.vault_path(),c.id,&v[0],&v[1],&v[2]){Ok(())=>"Запись обновлена".into(),Err(e)=>e};}},
            "vault_add"=>{if let Ok(v)=serde_json::from_str::<[String;3]>(&c.value){self.status=match vault::upsert(&self.vault_path(),&v[0],&v[1],&v[2]){Ok(())=>"Запись сохранена".into(),Err(e)=>e};}},
            "mute"=>self.mute(c.id),
            "tab_sounds"=>{self.profile.tab_sounds=c.value=="true";self.dirty=true;},
            "zoom_reset"|"zoom_step"=>{let tab=&self.tabs[self.index()];if let Some(v)=&tab.view{let mut z=1.0;let _=unsafe{v.controller().ZoomFactor(&mut z)};let next=if c.action=="zoom_reset"{1.0}else{(z+if c.value=="+"{0.1}else{-0.1}).clamp(0.25,5.0)};let _=unsafe{v.controller().SetZoomFactor(next)};self.profile.zoom.insert(host(&tab.url),next);self.dirty=true;self.show_zoom(next);}},
            "download_dir"=>{if let Some(p)=rfd::FileDialog::new().pick_folder(){self.profile.download_dir=p.to_string_lossy().into_owned();self.dirty=true;*self.download_settings.borrow_mut()=(self.profile.download_dir.clone(),self.profile.ask_download);}},
            "download_ask"=>{self.profile.ask_download=c.value=="true";self.dirty=true;*self.download_settings.borrow_mut()=(self.profile.download_dir.clone(),self.profile.ask_download);},
            "download_action"=>self.download_action(c.id,&c.value),
            "open_downloads"=>{self.panel="downloads".into();},
            "download_clear"=>{self.profile.downloads.clear();self.dirty=true;},
            "extension_refresh"=>self.refresh_extensions(),
            "extension_install"=>self.extension_install(),
            "extension_toggle"|"extension_remove"=>self.extension_action(&c.value,c.action=="extension_remove"),
            "sound_pack"=>{if crate::sounds::valid(&c.value){self.profile.sound_pack=c.value;self.dirty=true;}},
            "sound_volume"=>{if let Ok(v)=c.value.parse::<u8>(){self.profile.sound_volume=v.min(100);self.dirty=true;}},
            "sound_import"=>{if !self.private&&!self.secondary{if let Some(path)=rfd::FileDialog::new().add_filter("WAV PCM 16-bit",&["wav"]).pick_file(){self.status=match crate::sounds::import(self.root(),c.id==1,&path){Ok(())=>{self.profile.sound_pack="user_wav".into();self.dirty=true;"Звук загружен".into()},Err(e)=>e};}}},
            "sound_preview"=>{if crate::sounds::valid(&c.value){crate::sounds::play(&c.value,c.id==1,self.profile.sound_volume,self.root());}return},
            "download_notice_close"=>{self.download_notice=None;},
            "lock_setup"=>{if !self.private&&!self.secondary{let value=Zeroizing::new(c.value);if let Ok(v)=serde_json::from_str::<[String;2]>(&value){let v=Zeroizing::new(v);self.status=match crate::lock::setup(&self.lock_path(),&v[0],&v[1]){Ok(())=>"Пароль блокировки сохранён".into(),Err(e)=>e};self.update_lock_state();}}},
            "lock_disable"=>{if !self.private&&!self.secondary{let password=Zeroizing::new(c.value);self.status=match crate::lock::disable(&self.lock_path(),password.as_str()){Ok(())=>"Блокировка отключена".into(),Err(e)=>e};self.update_lock_state();}},
            "lock_browser"=>{match crate::lock::lock(&self.lock_path()){Ok(())=>{self.status.clear();self.update_lock_state();},Err(e)=>self.status=e}},
            "donate"=>self.add("https://www.donationalerts.com/r/ztdqe".into()),
            "chat"=>{self.panel.clear();self.toggle_chat();},
            "chat_tab"=>{self.chat_open=false;self.add("https://chatgpt.com/".into());},
            "sidebar_toggle"=>{self.profile.sidebar_hidden=!self.profile.sidebar_hidden;self.dirty=true;},
            "sidebar_set"=>{if let Ok(items)=serde_json::from_str::<Vec<String>>(&c.value){let valid=default_sidebar();let mut seen=HashSet::new();self.profile.sidebar=items.into_iter().filter(|v|valid.contains(v)&&seen.insert(v.clone())).collect();self.dirty=true;}},
            "shortcuts_set"=>{if let Ok(items)=serde_json::from_str::<Vec<Entry>>(&c.value){self.profile.shortcuts=items.into_iter().take(40).filter(|v|web_url(&v.url)&&v.title.len()<=256).collect();self.dirty=true;}},
            "ad_global"=>{self.profile.ad.enabled=c.value=="true";self.update_ads();},
            "ad_site"=>{let h=host(&self.tabs[self.index()].url);if self.profile.ad.enabled&&!h.is_empty(){if allowed_ad(&self.profile.ad,&h){self.profile.ad.exceptions.push(h);}else{self.profile.ad.exceptions.retain(|e|h!=*e&&!h.ends_with(&format!(".{e}")));}self.update_ads();}},
            "translate"=>{let u=self.tabs[self.index()].url.clone();if let Some(t)=translation_url(&u,false){self.navigate(&t);}else{self.status="Перевод недоступен для этого адреса".into();}},
            "translate_auto"=>{if !self.private{let u=self.tabs[self.index()].url.clone();let h=host(&u);if self.profile.auto_translate_sites.contains(&h){self.profile.auto_translate_sites.retain(|v|v!=&h);self.status="Автоперевод сайта выключен".into();self.dirty=true;}else if translation_url(&u,false).is_some(){self.profile.auto_translate_sites.push(h);self.status="Автоперевод сайта включён со следующей загрузки".into();self.dirty=true;}}},
            "ready" => {}, "new" => self.add(HOME.into()), "select" => self.select(c.id), "close" => self.close(c.id),
            "go" => self.navigate(&c.value), "home" => self.navigate(HOME),
            "back" | "forward" | "reload" => { self.panel.clear(); if let Some(v)=&self.tabs[self.index()].view { let _=match c.action.as_str(){"back"=>v.go_back(),"forward"=>v.go_forward(),_=>v.reload()}; } }
            "panel" => { self.chat_open=false; if matches!(c.value.as_str(),"history"|"bookmarks"|"settings"|"passwords"|"quick"|"ads"|"downloads") { if self.panel==c.value {self.panel.clear();} else {self.panel=c.value;} } },
            "page" => self.panel.clear(), "sleep" => self.discard(true),
            "auto" => {self.profile.auto_sleep=c.value=="true";self.dirty=true;},
            "pin" => {let id=if c.id==0{self.active}else{c.id};if let Some(t)=self.tabs.iter_mut().find(|t|t.id==id){t.pinned=!t.pinned;self.dirty=true;}},
            "restore"=>self.restore(c.id as usize),
            "duplicate"=>{if let Some(u)=self.tabs.iter().find(|t|t.id==c.id).map(|t|t.url.clone()){self.add(u);self.dirty=true;}},
            "open_background"=>{if web_url(&c.value){self.add_background(c.value);self.dirty=true;}},
            "remove_history"=>{self.profile.history.retain(|e|e.url!=c.value);self.dirty=true;},
            "theme"=>{if matches!(c.value.as_str(),"dark"|"light"|"system"){self.profile.theme=c.value;self.apply_theme();self.dirty=true;}},
            "startup_animation"=>{self.profile.startup_animation=c.value=="true";self.dirty=true;},
            "password_save"=>{self.profile.password_save=c.value=="true";self.apply_theme();self.dirty=true;},
            "bookmark" => {let t=&self.tabs[self.index()]; if web_url(&t.url) {let e=Entry{url:t.url.clone(),title:t.title.clone(),folder:String::new(),visited:0,pinned:false};if let Some(i)=self.profile.bookmarks.iter().position(|b|b.url==e.url){self.profile.bookmarks.remove(i);}else{self.profile.bookmarks.push(e);}self.dirty=true;}},
            "remove_bookmark"=>{self.profile.bookmarks.retain(|e|e.url!=c.value);self.dirty=true;},
            "clear_history"=>{self.profile.history.clear();self.profile.closed.clear();self.dirty=true;},
            "import_opera"=>self.import_opera(&c.value,false),
            "import_opera_folder"=>self.import_opera(&c.value,true),
            "import_tabs_folder"=>{if c.value.is_empty(){self.status="Выбери папку закладок".into();self.refresh();return}let entries=self.profile.bookmarks.iter().filter(|e|e.folder==c.value||e.folder.starts_with(&format!("{} / ",c.value))).cloned().collect();let (a,b)=self.import_tabs(entries);self.status=format!("Вкладок добавлено: {a}; пропущено: {b}");},
            "import_html"=>{if let Some(p)=rfd::FileDialog::new().add_filter("HTML",&["html","htm"]).pick_file(){match opera::html_bookmarks(&p){Ok(entries)=>{let mut seen:HashSet<_>=self.profile.bookmarks.iter().map(|e|(e.url.clone(),e.folder.clone())).collect();let before=self.profile.bookmarks.len();self.profile.bookmarks.extend(entries.into_iter().filter(|e|seen.insert((e.url.clone(),e.folder.clone()))));self.status=format!("Закладки: +{}",self.profile.bookmarks.len()-before);self.dirty=true;},Err(e)=>self.status=e}}},
            "import_text_tabs"=>{if let Some(p)=rfd::FileDialog::new().add_filter("TXT",&["txt"]).pick_file(){match opera::text_tabs(&p){Ok(entries)=>{let(a,b)=self.import_tabs(entries);self.status=format!("Вкладки: +{a}, пропущено {b}");},Err(e)=>self.status=e}}},
            "window_min"=>{self.window.set_minimized(true);return},
            "window_max"=>{self.window.set_maximized(!self.window.is_maximized());return},
            "window_resize"=>{let direction=match c.value.as_str(){"west"=>ResizeDirection::West,"east"=>ResizeDirection::East,"north"=>ResizeDirection::North,"northwest"=>ResizeDirection::NorthWest,"northeast"=>ResizeDirection::NorthEast,_=>ResizeDirection::SouthEast};if !self.window.is_maximized(){let _=self.window.drag_resize_window(direction);}return},
            "window_drag"=>{let _=self.window.drag_window();return},
            "import_passwords"=>self.import_passwords(),
            "fill_password"=>self.fill_password(c.id),
            "clear_passwords"=>{self.status=match vault::clear(&self.vault_path()){Ok(())=>"Хранилище Z очищено".into(),Err(e)=>e};},
            _=>{},
        }
        if matches!(c.action.as_str(),"new"|"select"|"close"|"go"|"home"|"import_tabs_folder"){self.dirty=true;}
        self.save(); self.refresh();if !self.status.is_empty(){self.notify();}
    }
    fn loaded(&mut self,id:u64,generation:u64,url:String) {
        if !web_url(&url) {return;}
        if let Some(t)=self.tabs.iter_mut().find(|t|t.id==id && t.generation==generation && t.view.is_some()) {
            // Ignore stale callbacks from a closed/discarded view when possible.
            if let Some(v)=&t.view { if let Ok(current)=v.url() {if current!=url {return;}} }
            let changed=t.url!=url;t.url=url.clone();self.dirty=true;
            let title=if changed||t.title=="Новая вкладка" {url.clone()}else{t.title.clone()};
            if !self.private && !host(&url).starts_with("sso.") && self.profile.history.first().map(|e|e.url.as_str())!=Some(url.as_str()) {self.profile.history.insert(0,Entry{title,url:url.clone(),folder:String::new(),visited:now_ms(),pinned:false});self.profile.history.truncate(MAX_HISTORY);self.dirty=true;}
        }
        if let Some(v)=self.tabs.iter().find(|t|t.id==id&&t.generation==generation&&t.url==url).and_then(|t|t.view.as_ref()){
            let z=self.profile.zoom.get(&host(&url)).copied().unwrap_or(1.0);let _=unsafe{v.controller().SetZoomFactor(z)};
            let p=self.proxy.clone();let _=v.evaluate_script_with_callback("document.title || ''",move|result|{if let Ok(title)=serde_json::from_str::<String>(&result){if !title.is_empty(){let _=p.send_event(Msg::Title(id,generation,title));}}});
        }
        if !self.private && id==self.active && self.profile.auto_translate_sites.contains(&host(&url)) && translation_url(&url,true).is_some() && !self.translated.contains(&(id,url.clone())) {
            if let Some(v)=self.tabs.iter().find(|t|t.id==id&&t.generation==generation).and_then(|t|t.view.as_ref()){
                let p=self.proxy.clone();let u=url.clone();let _=v.evaluate_script_with_callback("document.documentElement.lang || ''",move|result|{let lang=serde_json::from_str::<String>(&result).unwrap_or_default();let _=p.send_event(Msg::Language(id,generation,u.clone(),lang));});
            }
        }
        self.save();self.sync();
    }
    fn auto_translate(&mut self,id:u64,generation:u64,url:String,lang:String){
        if self.locked{return}
        let lang=lang.trim().to_ascii_lowercase();
        if self.private||id!=self.active||lang.is_empty()||lang=="und"||lang.split(['-','_']).next()==Some("ru")||!self.profile.auto_translate_sites.contains(&host(&url)){return;}
        let Some(target)=translation_url(&url,true)else{return};
        let Some(tab)=self.tabs.iter().find(|t|t.id==id&&t.generation==generation&&t.url==url)else{return};
        let Some(v)=&tab.view else{return};if v.url().ok().as_deref()!=Some(url.as_str()){return;}
        if self.translated.insert((id,url)){let _=v.load_url(&target);}
    }
}

pub fn run() -> Result<(),Box<dyn std::error::Error>> {
    // Initialize the Windows Runtime on the UI STA for Windows Hello.
    let _=unsafe{windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED)};
    let event_loop=EventLoopBuilder::<Msg>::with_user_event().build(); let proxy=event_loop.create_proxy();
    let icon=Icon::from_rgba(include_bytes!("../assets/icon.rgba").to_vec(),64,64).ok();
    let window=WindowBuilder::new().with_title("Z Browser").with_visible(false).with_decorations(false).with_theme(Some(Theme::Dark)).with_window_icon(icon).with_inner_size(LogicalSize::new(1280.0,800.0)).with_min_inner_size(LogicalSize::new(720.0,460.0)).build(&event_loop)?;
    let args:Vec<String>=std::env::args().skip(1).collect();let private=args.iter().any(|a|a=="--incognito");
    // Named mutex distinguishes the main session from independent URL/tear-off windows.
    #[link(name="kernel32")]extern "system"{fn CreateMutexW(attr:*const std::ffi::c_void,owner:i32,name:*const u16)->isize;fn GetLastError()->u32;}
    let name:Vec<u16>="Local\\ZBrowserPrimarySession".encode_utf16().chain(Some(0)).collect();
    let secondary=if private{false}else{unsafe{let h=CreateMutexW(std::ptr::null(),0,name.as_ptr());h==0||GetLastError()==183}};
    let external=args.iter().find(|a|web_url(a)||a.as_str()==HOME).cloned();
    let detached=args.iter().any(|a|a=="--new-window");
    let autostart=args.iter().any(|a|a=="--autostart")&&!private&&!detached;
    if autostart&&secondary{return Ok(())}
    let root=PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(||std::env::temp_dir().into_os_string())).join("ZBrowser");
    fs::create_dir_all(&root)?; let file=root.join("profile.json");
    let mut profile: Profile = if private{Profile::default()}else{fs::read(&file).ok().and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or_default()};
    if profile.theme_revision<2{profile.site_theme="dark".into();profile.theme_revision=2;}
    if let Some((_,encoded))=profile.avatar.split_once(','){if let Ok(bytes)=STANDARD.decode(encoded){if let Ok(normalized)=crate::avatar::normalize(&bytes){profile.avatar=normalized;}}}
    profile.downloads.retain(|d|!d.path.to_ascii_lowercase().ends_with(".crx"));for d in &mut profile.downloads{if matches!(d.state.as_str(),"loading"|"paused"){d.state="failed".into();}}
    if !private && profile.sidebar_revision==0 {if !profile.sidebar.contains(&"donate".to_string()){let i=profile.sidebar.iter().position(|k|k=="settings").unwrap_or(profile.sidebar.len());profile.sidebar.insert(i,"donate".into());}profile.sidebar_revision=1;}
    if profile.sidebar_revision<2{if !profile.sidebar.iter().any(|k|k=="lock_browser"){let i=profile.sidebar.iter().position(|k|k=="donate"||k=="settings").unwrap_or(profile.sidebar.len());profile.sidebar.insert(i,"lock_browser".into());}profile.sidebar_revision=2;}
    if profile.sound_revision==0{profile.sound_pack="ceramic".into();profile.sound_revision=1;}
    let (lock_enabled,locked)=crate::lock::state(&root.join("browser-lock.json"));
    std::env::set_var("WEBVIEW2_DEFAULT_BACKGROUND_COLOR",if theme_is_dark(&profile.theme){"FF101010"}else{"FFFFFFFF"});
    let theme_policy=Rc::new(RefCell::new(ThemePolicy::from_profile(&profile)));
    let context=WebContext::new(Some(root.join(if private{"WebView2-Private"}else{"WebView2"})));
    let p=proxy.clone();
    let mut shell_context=WebContext::new(Some(root.join("Interface")));
    // The splash uses only bundled assets and is created before the main UI.
    let start_minimized=autostart&&profile.startup_minimized;
    let mut splash:Option<(WebView,Window,Instant)>=None;
    if !start_minimized&&!locked&&!private&&!secondary&&!detached&&profile.startup_animation&&profile.animations!="off"{
        if let Ok(w)=WindowBuilder::new().with_title("Z Browser — Loading").with_visible(false).with_decorations(false).with_resizable(false).with_always_on_top(true).with_theme(Some(Theme::Dark)).with_inner_size(LogicalSize::new(320.0,320.0)).build(&event_loop){
            if let Some(m)=window.current_monitor().or_else(||w.current_monitor()){
                let pos=m.position();let ms=m.size();let ws=w.outer_size();
                w.set_outer_position(tao::dpi::PhysicalPosition::new(pos.x+(ms.width as i32-ws.width as i32)/2,pos.y+(ms.height as i32-ws.height as i32)/2));
            }
            let welcome=if profile.display_name.trim().is_empty(){"Welcome to Z Browser".to_owned()}else{format!("Welcome, {}",profile.display_name)};
            let welcome=welcome.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;");
            let html=include_str!("../assets/splash.html").replace("Welcome to Z Browser",&welcome);
            if let Ok(v)=WebViewBuilder::new_with_web_context(&mut shell_context).with_bounds(bounds(&w,true,true)).with_background_color((16,16,16,255)).with_html(html).with_navigation_handler(|u|u=="about:blank"||u.starts_with("data:text/html")).with_new_window_req_handler(|_,_|NewWindowResponse::Deny).with_browser_accelerator_keys(false).build_as_child(&w){
                #[link(name="user32")]extern "system"{fn GetAncestor(hwnd:isize,flags:u32)->isize;fn SetWindowRgn(hwnd:isize,rgn:isize,redraw:i32)->i32;}
                #[link(name="gdi32")]extern "system"{fn CreateRoundRectRgn(l:i32,t:i32,r:i32,b:i32,ew:i32,eh:i32)->isize;fn DeleteObject(obj:isize)->i32;}
                unsafe{let size=w.outer_size();let round=(32.0*w.scale_factor()) as i32;let region=CreateRoundRectRgn(0,0,size.width as i32+1,size.height as i32+1,round,round);if region!=0&&SetWindowRgn(GetAncestor(v.hwnd().0 as isize,2),region,1)==0{DeleteObject(region);}}
                w.set_visible(true);
                splash=Some((v,w,Instant::now()));
            }
        }
    }
    let shell_ready=Rc::new(Cell::new(false));
    let ready=shell_ready.clone();
    let shell=WebViewBuilder::new_with_web_context(&mut shell_context)
        .with_bounds(bounds(&window,true,true)).with_background_color((13,13,13,255))
        .with_html(UI).with_incognito(private).with_browser_accelerator_keys(false)
        .with_on_page_load_handler(move |event, _| { if matches!(event, PageLoadEvent::Finished) { ready.set(true); } })
        .with_navigation_handler(|u|u=="about:blank" || u.starts_with("data:text/html"))
        .with_new_window_req_handler(|_,_|NewWindowResponse::Deny)
        .with_ipc_handler(move |req|{if req.body().len()<131072 {let _=p.send_event(Msg::Ui(req.body().clone()));}})
        .build_as_child(&window)?;
    // WebView2 silently ignores InPrivate on ancient versions; never open a private browsing page there.
    if private{let mut v=PWSTR::null();unsafe{shell.environment().BrowserVersionString(&mut v)?;}let version=take_pwstr(v);if version.split('.').next().and_then(|s|s.parse::<u32>().ok()).unwrap_or(0)<101{return Err("Обнови WebView2 Runtime для режима инкогнито".into());}}
    configure_view(&shell,&profile.theme,false);
    let mut initial=vec![Tab{opener:None,id:1,url:HOME.into(),title:"Новая вкладка".into(),view:None,used:Instant::now(),pinned:false,generation:0,muted:false,audible:false}];
    if !secondary&&!detached&&profile.restore_session{for e in profile.open_tabs.iter().filter(|e|web_url(&e.url)).take(MAX_TABS-1){initial.push(Tab{opener:None,id:initial.len() as u64+1,url:e.url.clone(),title:e.title.clone(),view:None,used:Instant::now(),pinned:e.pinned,generation:0,muted:false,audible:false});}}
    let next=initial.len() as u64+1;
    let ad_settings=Rc::new(RefCell::new(profile.ad.clone()));
    let download_settings=Rc::new(RefCell::new((profile.download_dir.clone(),profile.ask_download)));
    let autostart_registered=!private&&crate::autostart::registered();
    let mut b=Browser{autostart_registered,tabs:initial,active:1,next,shell,context,_shell_context:shell_context,extension_view:None,extensions:Rc::new(RefCell::new(Vec::new())),downloads_live:Rc::new(RefCell::new(Vec::new())),download_settings,consent:None,profile,file,window,proxy,panel:String::new(),theme_policy,status:String::new(),focused:true,dirty:false,private,chat:None,chat_open:false,ad_settings,blocked:Rc::new(Cell::new(0)),ad_errors:false,last_private:None,translated:HashSet::new(),last_restore:None,secondary,oauth_busy:false,locked,lock_enabled,last_unlock:None,download_notice:None,overlay_rects:Vec::new(),zoom_notice:None,pending_transfer:None,installing:false,exit_after_transfer:false,modal_open:false};
    if !b.locked{if let Some(url)=external{b.navigate(&url);}}
    b.dirty=!private&&!secondary;b.save();b.refresh();
    if !private{crate::transfer::register(b.parent_hwnd());}
    if splash.is_none(){b.window.set_visible(true);if start_minimized{b.window.set_minimized(true);}}
    if detached {#[link(name="user32")]extern "system"{fn SetForegroundWindow(hwnd:isize)->i32;fn GetAncestor(hwnd:isize,flags:u32)->isize;fn BringWindowToTop(hwnd:isize)->i32;}unsafe{let h=GetAncestor(b.shell.hwnd().0 as isize,2);BringWindowToTop(h);SetForegroundWindow(h);}}
    #[link(name="user32")]extern "system"{fn GetAsyncKeyState(key:i32)->i16;}
    let mut chord=false;let mut restore_chord=false;let mut downloads_chord=false;let mut click_was=false;let mut esc_was=false;
    let mut last_tick=Instant::now();let mut last_system_dark=theme_is_dark(&b.profile.theme);
    let mut last_audio=Instant::now();
    let mut last_zoom=Instant::now();
    let mut last_lock_check=Instant::now();
    let mut splash_fade:Option<Instant>=None;
    event_loop.run(move |event,_,flow| {
        *flow=ControlFlow::WaitUntil(Instant::now()+Duration::from_millis(if b.focused||splash.is_some(){35}else{250}));
        if last_lock_check.elapsed()>=Duration::from_millis(250){last_lock_check=Instant::now();b.update_lock_state();b.poll_transfer();if b.exit_after_transfer{*flow=ControlFlow::Exit;return;}}
        match event {
            Event::WindowEvent{event,window_id,..} if window_id==b.window.id()=>match event {
                WindowEvent::CloseRequested=>{b.dirty=true;b.save();*flow=ControlFlow::Exit;},
                WindowEvent::Resized(_)|WindowEvent::ScaleFactorChanged{..}=>b.layout(),
                WindowEvent::Focused(f)=>{b.focused=f;b.memory();}, _=>{}
            },
            Event::UserEvent(Msg::Ui(s))=>{if let Ok(c)=serde_json::from_str::<Command>(&s){if c.action=="window_close" {b.dirty=true;b.save();*flow=ControlFlow::Exit;}else{b.command(c);}}},
            Event::UserEvent(Msg::ExtensionChanged(msg))=>{b.status=msg;b.refresh_extensions();b.sync();b.notify();},
            Event::UserEvent(Msg::CrxRequest(id))=>b.crx_request(id),
            Event::UserEvent(Msg::CrxReady(result))=>b.crx_ready(result),
            Event::UserEvent(Msg::DownloadChanged)=>{b.sync();},
            Event::UserEvent(Msg::DownloadStarted(id))=>{b.show_download_notice(id);},
            Event::UserEvent(Msg::OAuth(result))=>{b.oauth_busy=false;match result{Ok((name,avatar,provider,email))=>{b.profile.google_email=email;b.profile.display_name=name;b.profile.avatar=avatar;b.profile.provider=provider;b.dirty=true;},Err(e)=>b.status=e}b.save();b.sync();},
            Event::UserEvent(Msg::Popup(u,background))=>{if b.locked{return}if background{b.add_background(u);}else{b.add(u);}b.dirty=true;b.save();b.refresh();},
            Event::UserEvent(Msg::Link(id,generation,u,background,request))=>b.open_link(id,generation,u,background,request),
            Event::UserEvent(Msg::Loaded(id,generation,u))=>b.loaded(id,generation,u),
            Event::UserEvent(Msg::Language(id,generation,url,lang))=>b.auto_translate(id,generation,url,lang),
            Event::UserEvent(Msg::Title(id,generation,title))=>{if let Some(t)=b.tabs.iter_mut().find(|t|t.id==id && t.generation==generation && t.view.is_some()){t.title=title.chars().take(200).collect();if let Some(e)=b.profile.history.iter_mut().find(|e|e.url==t.url){e.title=t.title.clone();b.dirty=true;}}b.save();b.sync();},
            _=>{}
        }
        // Do not fade the startup window until the local shell is ready. A timeout
        // avoids trapping the user behind a splash if the load event is missing.
        if let Some((view,_,start))=splash.as_ref(){
            if splash_fade.is_none()&&start.elapsed()>=Duration::from_millis(1780)&&(shell_ready.get()||start.elapsed()>=Duration::from_secs(10)){
                let _=view.evaluate_script("document.documentElement.classList.add('leaving')");
                splash_fade=Some(Instant::now());
            }
        }
        if splash_fade.map(|t|t.elapsed()>=Duration::from_millis(220)).unwrap_or(false)&&splash.is_some(){
            b.window.set_visible(true);b.refresh();splash.take();
            #[link(name="user32")]extern "system"{fn SetForegroundWindow(hwnd:isize)->i32;fn GetAncestor(hwnd:isize,flags:u32)->isize;}
            unsafe{SetForegroundWindow(GetAncestor(b.shell.hwnd().0 as isize,2));}
        }
        if last_audio.elapsed()>=Duration::from_millis(750){last_audio=Instant::now();b.poll_audio();b.poll_downloads();b.poll_vault_consent();b.update_notice();}
        if b.focused&&!b.locked&&last_zoom.elapsed()>=Duration::from_millis(150){last_zoom=Instant::now();b.poll_zoom();}
        if last_tick.elapsed()>=Duration::from_secs(15){last_tick=Instant::now();if b.profile.auto_sleep{b.discard(false);}let dark=theme_is_dark(&b.profile.theme);if b.profile.theme=="system"&&dark!=last_system_dark{b.apply_theme();b.sync();}last_system_dark=dark;}
        let down=|k|unsafe{GetAsyncKeyState(k)<0};let foreground=!b.locked&&!b.modal_open&&b.is_foreground();let pressed=foreground&&down(0x11)&&down(0x10)&&down(0x4e);if pressed&&!chord{b.launch_private();b.sync();}chord=pressed;let restore_pressed=foreground&&down(0x11)&&down(0x10)&&down(0x54);if restore_pressed&&!restore_chord{b.restore(0);b.save();b.refresh();}restore_chord=restore_pressed;let jp=foreground&&down(0x11)&&down(0x4a);if jp&&!downloads_chord&&b.panel!="downloads"{b.panel="downloads".into();b.refresh();}downloads_chord=jp;
        let esc=foreground&&down(0x1b);if esc&&!esc_was&&!b.modal_open&&!b.panel.is_empty(){b.panel.clear();b.refresh();}esc_was=esc;
        let click=foreground&&down(1);if click&&!click_was&&b.drawer(){#[repr(C)]struct Pt{x:i32,y:i32}#[link(name="user32")]extern "system"{fn GetCursorPos(p:*mut Pt)->i32;fn ScreenToClient(h:isize,p:*mut Pt)->i32;fn GetAncestor(h:isize,f:u32)->isize;}let mut p=Pt{x:0,y:0};unsafe{if GetCursorPos(&mut p)!=0&&ScreenToClient(GetAncestor(b.shell.hwnd().0 as isize,2),&mut p)!=0{let scale=b.window.scale_factor();let edge=(if b.profile.sidebar_hidden{DRAWER}else{SIDE+DRAWER})*scale;if p.x as f64>edge&&p.y as f64>TOP*scale{b.panel.clear();b.refresh();}}}}click_was=click;
        if !matches!(*flow,ControlFlow::Exit){*flow=ControlFlow::WaitUntil(Instant::now()+Duration::from_millis(if b.focused||splash.is_some(){35}else{250}));}
    })
}

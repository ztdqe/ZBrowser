//! Register a per-user browser candidate; Windows retains the user's choice.
use std::{process::Command,os::windows::process::CommandExt};
fn reg(key:&str,name:Option<&str>,value:&str)->Result<(),String>{
    let mut c=Command::new("reg.exe");c.creation_flags(0x08000000).args(["add",key]);
    if let Some(n)=name{c.args(["/v",n]);}else{c.arg("/ve");}
    let o=c.args(["/t","REG_SZ","/d",value,"/f"]).output().map_err(|e|e.to_string())?;
    if !o.status.success(){return Err(format!("Не удалось зарегистрировать Z Browser: {}",o.status))}Ok(())
}
fn register()->Result<(),String>{
    let exe=std::env::current_exe().map_err(|e|e.to_string())?;
    let exe=exe.to_str().ok_or("Некорректный путь EXE")?;
    let cmd=format!("\"{exe}\" \"%1\"");let ico=format!("\"{exe}\",0");
    let cls=r"HKCU\Software\Classes\ZBrowser.URL";
    reg(cls,None,"Z Browser URL")?;reg(cls,Some("URL Protocol"),"")?;
    reg(&format!(r"{cls}\DefaultIcon"),None,&ico)?;
    reg(&format!(r"{cls}\shell\open\command"),None,&cmd)?;
    let app=r"HKCU\Software\Clients\StartMenuInternet\ZBrowser";
    reg(app,None,"Z Browser")?;
    reg(&format!(r"{app}\DefaultIcon"),None,&ico)?;
    reg(&format!(r"{app}\shell\open\command"),None,&format!("\"{exe}\""))?;
    let cap=format!(r"{app}\Capabilities");
    reg(&cap,Some("ApplicationName"),"Z Browser")?;reg(&cap,Some("ApplicationDescription"),"Z Browser web browser")?;reg(&cap,Some("ApplicationIcon"),&ico)?;
    for proto in ["http","https"]{reg(&format!(r"{cap}\URLAssociations"),Some(proto),"ZBrowser.URL")?;}
    reg(r"HKCU\Software\RegisteredApplications",Some("Z Browser"),r"Software\Clients\StartMenuInternet\ZBrowser\Capabilities")?;
    #[link(name="shell32")]extern "system"{fn SHChangeNotify(event:i32,flags:u32,a:*const std::ffi::c_void,b:*const std::ffi::c_void);}
    unsafe{SHChangeNotify(0x08000000,0,std::ptr::null(),std::ptr::null());}
    Ok(())
}
pub fn repair_if_registered(){let key=r"HKCU\Software\Classes\ZBrowser.URL\shell\open\command";if let Ok(out)=Command::new("reg.exe").creation_flags(0x08000000).args(["query",key,"/ve"]).output(){if out.status.success(){let _=register();}}}
pub fn register_and_open()->Result<(),String>{
    register()?;
    #[link(name="shell32")]extern "system"{fn ShellExecuteW(hwnd:isize,operation:*const u16,file:*const u16,parameters:*const u16,directory:*const u16,show:i32)->isize;}
    let wide=|s:&str|s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();let op=wide("open");
    for uri in ["ms-settings:defaultapps?registeredAppUser=Z%20Browser","ms-settings:defaultapps"]{let u=wide(uri);let r=unsafe{ShellExecuteW(0,op.as_ptr(),u.as_ptr(),std::ptr::null(),std::ptr::null(),1)};if r>32{return Ok(())}}
    Err("Открой Параметры Windows → Приложения → Приложения по умолчанию".into())
}

//! Explicit opt-in startup registration for the current Windows user only.
use std::{process::Command,os::windows::process::CommandExt};
const KEY:&str=r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const NAME:&str="Z Browser";
fn reg()->Command{let mut cmd=Command::new("reg.exe");cmd.creation_flags(0x08000000);cmd}
pub fn registered()->bool{reg().args(["query",KEY,"/v",NAME]).output().map(|o|o.status.success()).unwrap_or(false)}
pub fn set(enabled:bool)->Result<(),String>{
    let mut cmd=reg();
    if enabled {
        let path=std::env::current_exe().map_err(|e|e.to_string())?;
        let exe=path.to_str().ok_or("Некорректный путь к браузеру")?;
        let value=format!("\"{exe}\" --autostart");
        if value.encode_utf16().count()>260{return Err("Путь к браузеру слишком длинный для автозагрузки Windows".into())}
        cmd.args(["add",KEY,"/v",NAME,"/t","REG_SZ","/d",&value,"/f"]);
    }else{
        if !registered(){return Ok(())}
        cmd.args(["delete",KEY,"/v",NAME,"/f"]);
    }
    let result=cmd.output().map_err(|e|e.to_string())?;
    if !result.status.success(){return Err(format!("Не удалось изменить автозагрузку Windows: {}",result.status))}
    Ok(())
}

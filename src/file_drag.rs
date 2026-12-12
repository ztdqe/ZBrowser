//! Shell IDataObject drag, copy-only so dragging does not delete the download.
use std::{ffi::c_void,path::Path,os::windows::ffi::OsStrExt,ptr};
use windows::core::GUID;
#[link(name="shell32")]extern "system"{
 fn SHParseDisplayName(name:*const u16,ctx:*mut c_void,pidl:*mut *mut c_void,mask:u32,attrs:*mut u32)->i32;
 fn ILClone(p:*const c_void)->*mut c_void;
 fn ILRemoveLastID(p:*mut c_void)->i32;
 fn ILFindLastID(p:*const c_void)->*mut c_void;
 fn SHCreateDataObject(parent:*const c_void,count:u32,children:*const *const c_void,inner:*mut c_void,iid:*const GUID,out:*mut *mut c_void)->i32;
 fn SHDoDragDrop(hwnd:isize,data:*mut c_void,source:*mut c_void,allowed:u32,effect:*mut u32)->i32;
}
#[link(name="ole32")]extern "system"{fn OleInitialize(reserved:*mut c_void)->i32;fn OleUninitialize();fn CoTaskMemFree(p:*mut c_void);}
#[link(name="user32")]extern "system"{fn GetAsyncKeyState(key:i32)->i16;fn ReleaseCapture()->i32;}
unsafe fn release(p:*mut c_void){let table=*(p as *const *const *const c_void);let f:extern "system" fn(*mut c_void)->u32=std::mem::transmute(*table.add(2));f(p);}
#[repr(C)]struct FormatEtc{format:u16,target:*mut c_void,aspect:u32,index:i32,tymed:u32}
#[repr(C)]struct Medium{tymed:u32,handle:*mut c_void,release:*mut c_void}
#[link(name="kernel32")]extern "system"{fn GlobalAlloc(flags:u32,size:usize)->*mut c_void;fn GlobalLock(h:*mut c_void)->*mut c_void;fn GlobalUnlock(h:*mut c_void)->i32;fn GlobalFree(h:*mut c_void)->*mut c_void;}
unsafe fn add_hdrop(data:*mut c_void,path:&Path)->Result<(),String>{let name:Vec<u16>=path.as_os_str().encode_wide().chain([0,0]).collect();let size=20+name.len()*2;let h=GlobalAlloc(0x42,size);if h.is_null(){return Err("Нет памяти для перетаскивания".into())}let p=GlobalLock(h) as *mut u8;if p.is_null(){GlobalFree(h);return Err("Не удалось подготовить DROPFILES".into())}std::ptr::write_unaligned(p.cast::<u32>(),20);std::ptr::write_unaligned(p.add(16).cast::<u32>(),1);std::ptr::copy_nonoverlapping(name.as_ptr().cast::<u8>(),p.add(20),name.len()*2);GlobalUnlock(h);let fmt=FormatEtc{format:15,target:ptr::null_mut(),aspect:1,index:-1,tymed:1};let med=Medium{tymed:1,handle:h,release:ptr::null_mut()};let table=*(data as *const *const *const c_void);let set:extern "system" fn(*mut c_void,*const FormatEtc,*const Medium,i32)->i32=std::mem::transmute(*table.add(7));let result=set(data,&fmt,&med,1);if result<0{GlobalFree(h);return Err("Не удалось добавить CF_HDROP".into())}Ok(())}
pub fn start(hwnd:isize,path:&Path)->Result<(),String>{if !path.is_file(){return Err("Файл не найден".into())}unsafe{
    if GetAsyncKeyState(1)>=0{return Ok(())} // no delayed drag after button release
    let init=OleInitialize(ptr::null_mut());if init<0{return Err(format!("OLE: {init:#x}"))}
    let result=(||{let mut full=ptr::null_mut();let w:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();let hr=SHParseDisplayName(w.as_ptr(),ptr::null_mut(),&mut full,0,ptr::null_mut());if hr<0||full.is_null(){return Err("Не удалось получить объект файла".into())}
        let parent=ILClone(full);if parent.is_null(){CoTaskMemFree(full);return Err("Не удалось получить папку".into())}ILRemoveLastID(parent);let child=ILFindLastID(full) as *const c_void;
        let iid=GUID::from_u128(0x0000010e_0000_0000_c000_000000000046);let mut data=ptr::null_mut();let hr=SHCreateDataObject(parent,1,&child,ptr::null_mut(),&iid,&mut data);if hr<0||data.is_null(){CoTaskMemFree(parent);CoTaskMemFree(full);return Err("Не удалось подготовить файл для перетаскивания".into())}
        if let Err(e)=add_hdrop(data,path){release(data);CoTaskMemFree(parent);CoTaskMemFree(full);return Err(e)}ReleaseCapture();let mut effect=0;let hr=SHDoDragDrop(hwnd,data,ptr::null_mut(),1,&mut effect);release(data);CoTaskMemFree(parent);CoTaskMemFree(full);if hr<0{Err(format!("Drag and drop: {hr:#x}"))}else{Ok(())}
    })();OleUninitialize();result
}}

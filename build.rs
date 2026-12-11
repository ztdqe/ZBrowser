fn main() {
    println!("cargo:rerun-if-changed=assets/z.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/z.ico");
        res.set("ProductName", "Z Browser");
        res.set("FileDescription", "Z Browser");
        res.compile().expect("Windows icon resource compilation failed");
    }
}

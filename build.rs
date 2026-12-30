fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/app.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("ProductName", "Quietlist");
        res.set("FileDescription", "Quietlist Desktop To-Do Widget");
        res.compile().expect("failed to embed Windows icon resource");
    }
}

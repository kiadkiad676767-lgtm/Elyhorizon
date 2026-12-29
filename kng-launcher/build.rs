fn main() {
    println!("cargo:rerun-if-changed=assets/king-client.ico");

    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/king-client.ico");
        resource.compile().expect("embed King Client icon");
    }
}

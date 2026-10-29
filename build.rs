fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set("FileDescription", "Sentinel Monitor");
        res.set("ProductName", "Sentinel Monitor");
        res.set("OriginalFilename", "sentinel-monitor.exe");
        res.set("LegalCopyright", "Copyright (C) 2026 ALDINAL");
        if let Err(e) = res.compile() {
            eprintln!("Failed to compile windows resource: {}", e);
        }
    }
}

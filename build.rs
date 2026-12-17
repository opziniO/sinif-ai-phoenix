fn main() {
    let inc_lib = pkg_config::Config::new()
        .cargo_metadata(false)
        .probe("opencv4")
        .expect("opencv4 bulunamadi! Once: sudo apt install libopencv-dev pkg-config");

    let mut build = cc::Build::new();
    build
        .cpp(true)
        .file("native/vision_bridge.cpp")
        .flag_if_supported("-std=c++17")
        .flag_if_supported("-march=x86-64")
        .flag_if_supported("-mtune=generic")
        .flag_if_supported("-O2");

    for inc in &inc_lib.include_paths {
        build.include(inc);
    }
    build.compile("vision_bridge");

    pkg_config::Config::new()
        .probe("opencv4")
        .expect("opencv4 link bilgisi okunamadi");

    println!("cargo:rerun-if-changed=native/vision_bridge.cpp");
    println!("cargo:rerun-if-changed=native/vision_bridge.h");
}
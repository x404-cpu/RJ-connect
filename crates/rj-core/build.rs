use std::path::Path;

fn main() {
    let src = Path::new("../../native/jmusupplicant/src");
    println!("cargo:rerun-if-changed={}", src.display());
    let mut build = cc::Build::new();
    let linux = std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "linux";
    build
        .std("c11")
        .include(src)
        .file(src.join("construct_eap_frames.c"));
    if linux {
        build
            .define("_DEFAULT_SOURCE", None)
            .flag("-fno-strict-aliasing")
            .file(src.join("linux/network.c"));
    } else {
        build
            .flag("/utf-8")
            .define("_CRT_SECURE_NO_WARNINGS", None)
            .define("WIN32_LEAN_AND_MEAN", None);
        for file in ["adapter", "capture"] {
            build.file(src.join("windows").join(format!("{file}.c")));
        }
    }
    for file in ["auth", "jmu"] {
        build.file(src.join("windows").join(format!("{file}.c")));
    }
    for file in [
        "byte_order",
        "mento_md5",
        "mento_myfun",
        "mentohustV4",
        "rjmd5",
        "rjripemd128",
        "rjsha1",
        "rjtiger",
        "rjtiger_sbox",
        "rjwhirlpool",
        "rjwhirlpool_sbox",
    ] {
        build.file(src.join("mentohust_encryption").join(format!("{file}.c")));
    }
    build.compile("jmusupplicant");
    if linux {
        return;
    }
    println!("cargo:rustc-link-lib=iphlpapi");
    println!("cargo:rustc-link-lib=ws2_32");
}

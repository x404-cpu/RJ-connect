use std::path::Path;

fn main() {
    let src = Path::new("../../native/jmusupplicant/src");
    println!("cargo:rerun-if-changed={}", src.display());
    let mut build = cc::Build::new();
    build
        .std("c11")
        .flag("/utf-8")
        .define("_CRT_SECURE_NO_WARNINGS", None)
        .define("WIN32_LEAN_AND_MEAN", None)
        .include(src)
        .file(src.join("construct_eap_frames.c"));

    for file in ["adapter", "auth", "capture", "jmu"] {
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
    println!("cargo:rustc-link-lib=iphlpapi");
    println!("cargo:rustc-link-lib=ws2_32");
}

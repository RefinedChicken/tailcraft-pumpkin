fn main() {
    println!("cargo:rerun-if-env-changed=TAILCRAFT_HELPER_BIN");
    match std::env::var("TAILCRAFT_HELPER_BIN") {
        Ok(path) => println!("cargo:rerun-if-changed={path}"),
        Err(_) => panic!("TAILCRAFT_HELPER_BIN is not set: build with scripts/build.sh"),
    }
}

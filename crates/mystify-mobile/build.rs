fn main() {
    // The messages are those of the desktop app.
    let dir = "../mystify/src/connect";
    println!("cargo:rerun-if-changed={dir}/wire.proto");
    protobuf_codegen::Codegen::new()
        .pure()
        .include(dir)
        .input(format!("{dir}/wire.proto"))
        .cargo_out_dir("connect")
        .run_from_script();
}

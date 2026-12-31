// Prints the shaders named to it, one after another as one, as Metal: near enough to C++ for ../translate.py to make that of it.
use naga::{back::msl, valid::*};
fn main() {
    let src: String = std::env::args().skip(1).map(|p| std::fs::read_to_string(p).unwrap() + "\n").collect();
    let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
    let info = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).unwrap();
    let mut o = msl::Options::default();
    o.lang_version = (2, 4);
    o.fake_missing_bindings = true;
    o.zero_initialize_workgroup_memory = false;
    o.force_loop_bounding = false;
    let off = naga::proc::BoundsCheckPolicy::Unchecked;
    o.bounds_check_policies = naga::proc::BoundsCheckPolicies { index: off, buffer: off, image_load: off, binding_array: off };
    let (text, _) = msl::write_string(&module, &info, &o, &Default::default()).unwrap();
    print!("{text}");
}

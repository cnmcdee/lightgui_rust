use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, Debug)]
struct Probe { ok: bool, name: String }

fn main() {
    println!("gtk {}.{}.{}", gtk::major_version(), gtk::minor_version(), gtk::micro_version());
    let _ctx = glib::MainContext::default(); println!("glib MainContext ok");
    let _ = cairo::Format::ARgb32;
    let _ = gdk::ModifierType::empty();
    let _ = gio::File::for_path("/tmp");
    let _ = x11rb::CURRENT_TIME;
    let p = Probe { ok: true, name: "probe".into() };
    let s = serde_json::to_string(&p).unwrap();
    let back: Probe = serde_json::from_str(&s).unwrap();
    println!("serde roundtrip ok: {:?}", back);
    println!("probe ok");
}

use std::time::{Duration, Instant};

#[cfg(windows)]
#[link(name = "winmm")]
unsafe extern "system" {}

fn main() {
    // Use hid.rs via library
    use xiaomi_speaker_control::hid::HidDevice;
    let mut dev = match HidDevice::open_vendor_hid() {
        Ok(d) => d,
        Err(e) => { eprintln!("open err: {e}"); return; }
    };
    println!("请立刻拨动音箱音量轮盘（20秒监测）...");
    let t0 = Instant::now();
    let mut last = None;
    let mut errs = 0u32;
    while t0.elapsed() < Duration::from_secs(20) {
        match dev.query_state() {
            Ok(s) => {
                let cur = (s.volume, s.channel, s.light_brightness);
                if Some(cur) != last {
                    println!("t={:5.2}s  volume116={} ({}%)  channel={}  lightBrightness={}",
                        t0.elapsed().as_secs_f64(), s.volume, s.volume_percent(), s.channel, s.light_brightness);
                    last = Some(cur);
                }
            }
            Err(e) => {
                errs += 1;
                if errs % 5 == 1 { println!("t={:5.2}s err: {}", t0.elapsed().as_secs_f64(), e); }
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    dev.close();
    println!("done errs={errs}");
}

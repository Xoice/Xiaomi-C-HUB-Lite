//! B03-HID 协议帧构造与解析（纯函数，无 IO，方便单元测试）。
//! 接口签名固定，供 hid.rs / worker.rs 调用。
use crate::types::{DeviceState, LightEffect};

pub const PARAM_LIGHT_EFFECT: u8 = 48;     // 0x30 灯效 1..6
pub const PARAM_LIGHT_BRIGHTNESS: u8 = 49; // 0x31 亮度 1..10
pub const PARAM_LIGHT_TONE: u8 = 50;       // 0x32 灯效提示音 0/1
pub const PARAM_LIGHT_ON: u8 = 52;         // 0x34 灯效总开关 0/1
pub const PARAM_SOUND_PRESET: u8 = 64;     // 0x40 音效 0..4
pub const PARAM_SOUND_TONE: u8 = 65;       // 0x41 音效提示音 0/1
pub const PARAM_VOLUME: u8 = 116;          // 0x74 音量 0..16
pub const PARAM_CHANNEL: u8 = 133;      // 0x85 通道 0=USB 1=蓝牙 2=AUX
pub const PARAM_CHANNEL_PROMPT_FLAG: u8 = 134; // 0x86 通道提示音开关 0/1
pub const PARAM_CHANNEL_PROMPT_VOL: u8 = 135;  // 0x87 通道提示音大小 0=小 1=默认 2=大
pub const PARAM_EQ: u8 = 140;              // 0x8c 10 段 EQ（每段线上字节 = dB + 6，0..=12）
pub const PARAM_POWER_NOTICE: u8 = 142;        // 0x8e 开机/关机提示音（142 极性按 1开0关实现，如真机实测相反再调）
pub const PARAM_BASE_QUERY: u8 = 144;      // 0x90 BaseQuery

pub fn base_query_frame() -> [u8; 8] {
    [0xa5, 0x5a, 0xfc, 0x03, PARAM_BASE_QUERY, 0x03, 0x00, 0x16]
}

pub fn set_param_frame(param: u8, value: u8) -> [u8; 8] {
    [0xa5, 0x5a, 0xfc, 0x03, param, 0x02, value, 0x16]
}

/// 构造 10 段 EQ 写帧：a5 5a fc 0c 8c 02 <10 字节 dB+6> 16（共 17 字节：4 + L=12 + 1）
pub fn set_eq_frame(values_db: &[i8; 10]) -> [u8; 17] {
    let mut frame = [0u8; 17];
    frame[0..6].copy_from_slice(&[0xa5, 0x5a, 0xfc, 0x0c, PARAM_EQ, 0x02]);
    for (i, &v) in values_db.iter().enumerate() {
        frame[6 + i] = (v.clamp(-6, 6) + 6) as u8;
    }
    frame[16] = 0x16;
    frame
}

/// 解析 Feature 读返回的数据（支持传入 129B 含 report id 0 的原始缓冲，或 buf[0]==0xa5 的帧切片）。
///
/// 真机 BaseQuery 响应中 `frame[3]`（L = 0x62）并不可靠（末尾 142/143 超出 6+L 范围），
/// 因此与官方渲染端一致采用朴素步进 1 扫描：只接受白名单参数 ID，避免把 TLV 值误判为参数。
pub fn parse_feature_report(buf: &[u8]) -> Result<DeviceState, String> {
    // 兼容 129 字节 Feature 原始缓冲（byte0 = report id 0，帧从 byte1 开始）与直接帧切片。
    let frame: &[u8] = if buf.len() >= 4 && buf[0] == 0 && buf[1..4] == [0xa5, 0x5a, 0xfc] {
        &buf[1..]
    } else {
        buf
    };

    if frame.len() < 8 {
        return Err(format!("响应缓冲过短：{} 字节", frame.len()));
    }
    if frame[0..3] != [0xa5, 0x5a, 0xfc] {
        return Err(format!(
            "响应帧头错误：{:02x} {:02x} {:02x}",
            frame[0], frame[1], frame[2]
        ));
    }

    let mut st = DeviceState {
        // 缺失字段时的合理默认
        volume: 0,
        light_effect: LightEffect::Breath,
        light_brightness: 10,
        light_tone: false,
        rgb_light_on: false,
        sound_preset: 0,
        sound_tone: false,
        tx_version: 0,
        bt_version: 0,
        rx_connected: false,
        channel: 0,
        pid: 0xD003,
        channel_prompt: true,
        channel_prompt_level: 1,
        power_notice: true,
        eq: [0; 10],
    };

    let body = &frame[6..];
    let mut i = 0;
    while i < body.len() {
        // 结束标记 0x16 且其后全为 0（缓冲填充）则停止扫描。
        if body[i] == 0x16 && body[i + 1..].iter().all(|&b| b == 0) {
            break;
        }
        if i + 2 < body.len() && body[i + 1] == 1 {
            let v = body[i + 2];
            match body[i] {
                48 => st.light_effect = LightEffect::from_u8(v),
                49 => st.light_brightness = v,
                50 => st.light_tone = v != 0,
                52 => st.rgb_light_on = v != 0,
                64 => st.sound_preset = v,
                65 => st.sound_tone = v != 0,
                113 => st.bt_version = v,
                116 => st.volume = v,
                119 => st.tx_version = v,
                121 => st.rx_connected = v != 0,
                134 => st.channel_prompt = v != 0,
                135 => st.channel_prompt_level = v.min(2),
                142 => st.power_notice = v != 0,
                _ => {}
            }
        } else if i + 2 < body.len() && body[i] == 133 && body[i + 1] == 4 {
            let vals = &body[i + 2..i + 6];
            st.channel = vals.iter().position(|&v| v == 2).unwrap_or(0);
        } else if i + 12 <= body.len() && body[i] == PARAM_EQ && body[i + 1] == 10 {
            for j in 0..10 {
                let b = body[i + 2 + j];
                st.eq[j] = if b <= 12 { b as i8 - 6 } else { 0 };
            }
        }
        i += 1;
    }

    Ok(st)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_to_bytes(s: &str) -> Vec<u8> {
        s.as_bytes()
            .chunks_exact(2)
            .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
            .collect()
    }

    #[test]
    fn builds_expected_frames() {
        assert_eq!(base_query_frame(), [0xa5, 0x5a, 0xfc, 0x03, 0x90, 0x03, 0x00, 0x16]);
        assert_eq!(set_param_frame(116, 10), [0xa5, 0x5a, 0xfc, 0x03, 0x74, 0x02, 0x0a, 0x16]);
    }

    #[test]
    fn parses_real_device_frame_direct() {
        let hex = "a55afc62900330010631010a32010133010234010140010441010142010271013174010477010e78010079010000000000000080010181010a82010183010184010f8504020101018601018701028801008901008a01008b01008c0a060606060606060606068e01018f010016";
        let frame = hex_to_bytes(hex);
        let st = parse_feature_report(&frame).unwrap();
        assert_eq!(st.volume, 4);
        assert_eq!(st.light_effect, LightEffect::Breath);
        assert_eq!(st.light_brightness, 10);
        assert!(st.light_tone);
        assert!(st.rgb_light_on);
        assert_eq!(st.sound_preset, 4);
        assert!(st.sound_tone);
        assert_eq!(st.bt_version, 49);
        assert_eq!(st.tx_version, 14);
        assert!(!st.rx_connected);
        assert_eq!(st.channel, 0);
        assert!(st.channel_prompt);
        assert_eq!(st.channel_prompt_level, 2);
        assert!(st.power_notice);
        assert_eq!(st.eq, [0; 10]);
        assert_eq!(set_param_frame(PARAM_CHANNEL_PROMPT_FLAG, 0), [0xa5, 0x5a, 0xfc, 0x03, 134, 0x02, 0, 0x16]);
        assert_eq!(set_param_frame(PARAM_CHANNEL_PROMPT_VOL, 2), [0xa5, 0x5a, 0xfc, 0x03, 135, 0x02, 2, 0x16]);
        assert_eq!(set_param_frame(PARAM_POWER_NOTICE, 1), [0xa5, 0x5a, 0xfc, 0x03, 142, 0x02, 1, 0x16]);
    }

    #[test]
    fn parses_129_byte_feature_buffer_and_channel_index() {
        let hex = "a55afc62900330010631010a32010133010234010140010441010142010271013174010477010e78010079010000000000000080010181010a82010183010184010f8504020101018601018701028801008901008a01008b01008c0a060606060606060606068e01018f010016";
        let mut raw = vec![0u8; 129];
        let frame = hex_to_bytes(hex);
        raw[1..1 + frame.len()].copy_from_slice(&frame);
        assert_eq!(parse_feature_report(&raw).unwrap().volume, 4);

        // 把 133 的值改为 [1, 2, 1, 1] -> channel = 1
        let pos = raw.windows(2).position(|w| w == [133, 4]).unwrap();
        raw[pos + 2..pos + 6].copy_from_slice(&[1, 2, 1, 1]);
        assert_eq!(parse_feature_report(&raw).unwrap().channel, 1);
    }

    #[test]
    fn rejects_bad_header_and_short_buffer() {
        assert!(parse_feature_report(&[0u8; 4]).is_err());
        assert!(parse_feature_report(&[0, 1, 2, 3, 4, 5, 6, 7]).is_err());
    }

    #[test]
    fn parses_nonzero_eq_and_ignores_out_of_range_bytes() {
        let hex = "a55afc62900330010631010a4001047901000000000000008c0a030a06000c0d010608038e010116";
        let frame = hex_to_bytes(hex);
        let st = parse_feature_report(&frame).unwrap();
        assert_eq!(st.eq, [-3, 4, 0, -6, 6, 0, -5, 0, 2, -3].map(|v: i32| v as i8));
    }

    #[test]
    fn builds_set_eq_frame_with_clamp() {
        assert_eq!(
            set_eq_frame(&[0; 10]),
            [0xa5, 0x5a, 0xfc, 0x0c, 0x8c, 0x02, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 0x16]
        );
        let f = set_eq_frame(&[-12, 12, -6, 6, -1, 1, 0, 3, -3, 20]);
        assert_eq!(
            f,
            [0xa5, 0x5a, 0xfc, 0x0c, 0x8c, 0x02, 0, 12, 0, 12, 5, 7, 6, 9, 3, 12, 0x16]
        );
    }
}

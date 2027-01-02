use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::Duration;

use flate2::Compression;
use flate2::write::ZlibEncoder;

use crate::DisplayError;

use super::*;

#[test]
fn qemu_extended_key_event_negotiates_and_sends_exact_12_byte_wire_format() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();

        // RFB 3.8 handshake (Security None, shared).
        stream.write_all(b"RFB 003.008\n").unwrap();
        let mut client_ver = [0u8; 12];
        stream.read_exact(&mut client_ver).unwrap();
        stream.write_all(&[1, 1]).unwrap();
        let mut chosen = [0u8; 1];
        stream.read_exact(&mut chosen).unwrap();
        stream.write_all(&0u32.to_be_bytes()).unwrap();
        let mut client_init = [0u8; 1];
        stream.read_exact(&mut client_init).unwrap();

        let mut init = Vec::new();
        init.extend_from_slice(&4u16.to_be_bytes());
        init.extend_from_slice(&4u16.to_be_bytes());
        init.extend_from_slice(&[0u8; 16]);
        init.extend_from_slice(&4u32.to_be_bytes());
        init.extend_from_slice(b"qemu");
        stream.write_all(&init).unwrap();

        let mut pf = [0u8; 20];
        stream.read_exact(&mut pf).unwrap();

        let mut enc_hdr = [0u8; 4];
        stream.read_exact(&mut enc_hdr).unwrap();
        assert_eq!(enc_hdr[0], MSG_SET_ENCODINGS);
        let count = u16::from_be_bytes([enc_hdr[2], enc_hdr[3]]) as usize;
        let mut encodings = Vec::with_capacity(count);
        for _ in 0..count {
            let mut e = [0u8; 4];
            stream.read_exact(&mut e).unwrap();
            encodings.push(i32::from_be_bytes(e));
        }
        assert!(
            encodings.contains(&ENCODING_QEMU_EXTENDED_KEY),
            "client must advertise -258"
        );

        // Announce QEMU Extended Key Event (-258) with 0 payload bytes.
        let mut announce = vec![SERVER_MSG_FRAMEBUFFER_UPDATE, 0];
        announce.extend_from_slice(&1u16.to_be_bytes()); // 1 rect
        announce.extend_from_slice(&0u16.to_be_bytes()); // x
        announce.extend_from_slice(&0u16.to_be_bytes()); // y
        announce.extend_from_slice(&0u16.to_be_bytes()); // w
        announce.extend_from_slice(&0u16.to_be_bytes()); // h
        announce.extend_from_slice(&ENCODING_QEMU_EXTENDED_KEY.to_be_bytes());
        stream.write_all(&announce).unwrap();
        stream.flush().unwrap();

        // Expect AltGr (0xB8) down, Numpad `/` (0xB5) down, Numpad `/` up, AltGr up.
        let expected: [(u16, u32, u32); 4] =
            [(1, 0, 0xB8), (1, 0, 0xB5), (0, 0, 0xB5), (0, 0, 0xB8)];
        for (exp_down, exp_sym, exp_code) in expected {
            let mut msg = [0u8; 12];
            stream.read_exact(&mut msg).unwrap();
            assert_eq!(msg[0], 255);
            assert_eq!(msg[1], 0);
            assert_eq!(u16::from_be_bytes([msg[2], msg[3]]), exp_down);
            assert_eq!(
                u32::from_be_bytes([msg[4], msg[5], msg[6], msg[7]]),
                exp_sym
            );
            assert_eq!(
                u32::from_be_bytes([msg[8], msg[9], msg[10], msg[11]]),
                exp_code
            );
        }
    });

    let stop = AtomicBool::new(false);
    let mut client = RfbClient::connect(addr, &stop).unwrap();
    assert!(!client.supports_extended_key());

    let ev = client.poll_server_message(&stop).unwrap();
    assert_eq!(ev, ServerEvent::Ignored);
    assert!(client.supports_extended_key());

    client.send_extended_key_event(0, 0xB8, true).unwrap();
    client.send_extended_key_event(0, 0xB5, true).unwrap();
    client.send_extended_key_event(0, 0xB5, false).unwrap();
    client.send_extended_key_event(0, 0xB8, false).unwrap();

    server.join().unwrap();
}

#[test]
fn extended_desktop_size_parses_screen_metadata_and_resizes_framebuffer() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();

        // RFB 3.8 handshake (Security None, shared).
        stream.write_all(b"RFB 003.008\n").unwrap();
        let mut client_ver = [0u8; 12];
        stream.read_exact(&mut client_ver).unwrap();
        stream.write_all(&[1, 1]).unwrap();
        let mut chosen = [0u8; 1];
        stream.read_exact(&mut chosen).unwrap();
        stream.write_all(&0u32.to_be_bytes()).unwrap();
        let mut client_init = [0u8; 1];
        stream.read_exact(&mut client_init).unwrap();

        let mut init = Vec::new();
        init.extend_from_slice(&800u16.to_be_bytes());
        init.extend_from_slice(&600u16.to_be_bytes());
        init.extend_from_slice(&[0u8; 16]);
        init.extend_from_slice(&4u32.to_be_bytes());
        init.extend_from_slice(b"qemu");
        stream.write_all(&init).unwrap();

        let mut pf = [0u8; 20];
        stream.read_exact(&mut pf).unwrap();

        let mut enc_hdr = [0u8; 4];
        stream.read_exact(&mut enc_hdr).unwrap();
        let count = u16::from_be_bytes([enc_hdr[2], enc_hdr[3]]) as usize;
        let mut encodings = Vec::with_capacity(count);
        for _ in 0..count {
            let mut e = [0u8; 4];
            stream.read_exact(&mut e).unwrap();
            encodings.push(i32::from_be_bytes(e));
        }
        assert!(
            encodings.contains(&ENCODING_EXTENDED_DESKTOP_SIZE),
            "client must advertise -308"
        );

        // 1) Initial announcement with unchanged size (800x600) and 2 screens.
        let mut announce = vec![SERVER_MSG_FRAMEBUFFER_UPDATE, 0];
        announce.extend_from_slice(&1u16.to_be_bytes());
        announce.extend_from_slice(&0u16.to_be_bytes()); // reason = server
        announce.extend_from_slice(&0u16.to_be_bytes()); // status = OK
        announce.extend_from_slice(&800u16.to_be_bytes());
        announce.extend_from_slice(&600u16.to_be_bytes());
        announce.extend_from_slice(&ENCODING_EXTENDED_DESKTOP_SIZE.to_be_bytes());
        announce.extend_from_slice(&[2, 0, 0, 0]); // 2 screens + padding
        // Primary screen id = 0x12345678, flags = 0x00000001.
        announce.extend_from_slice(&0x1234_5678u32.to_be_bytes());
        announce.extend_from_slice(&0u16.to_be_bytes());
        announce.extend_from_slice(&0u16.to_be_bytes());
        announce.extend_from_slice(&800u16.to_be_bytes());
        announce.extend_from_slice(&600u16.to_be_bytes());
        announce.extend_from_slice(&0x0000_0001u32.to_be_bytes());
        // Secondary screen (must be drained cleanly).
        announce.extend_from_slice(&0x0000_0002u32.to_be_bytes());
        announce.extend_from_slice(&800u16.to_be_bytes());
        announce.extend_from_slice(&0u16.to_be_bytes());
        announce.extend_from_slice(&640u16.to_be_bytes());
        announce.extend_from_slice(&480u16.to_be_bytes());
        announce.extend_from_slice(&0x0000_0000u32.to_be_bytes());
        stream.write_all(&announce).unwrap();
        stream.flush().unwrap();

        // Expect one SetDesktopSize message with rounded/clamped dimensions (1280x720)
        // and the primary screen's id and flags.
        let mut req = [0u8; 24];
        stream.read_exact(&mut req).unwrap();
        assert_eq!(
            req,
            encode_set_desktop_size(1280, 720, 0x1234_5678, 0x0000_0001)
        );

        // 2) Confirm resize to 1280x720 with 1 screen.
        let mut resized = vec![SERVER_MSG_FRAMEBUFFER_UPDATE, 0];
        resized.extend_from_slice(&1u16.to_be_bytes());
        resized.extend_from_slice(&1u16.to_be_bytes()); // reason = client
        resized.extend_from_slice(&0u16.to_be_bytes()); // status = OK
        resized.extend_from_slice(&1280u16.to_be_bytes());
        resized.extend_from_slice(&720u16.to_be_bytes());
        resized.extend_from_slice(&ENCODING_EXTENDED_DESKTOP_SIZE.to_be_bytes());
        resized.extend_from_slice(&[1, 0, 0, 0]);
        resized.extend_from_slice(&0x1234_5678u32.to_be_bytes());
        resized.extend_from_slice(&0u16.to_be_bytes());
        resized.extend_from_slice(&0u16.to_be_bytes());
        resized.extend_from_slice(&1280u16.to_be_bytes());
        resized.extend_from_slice(&720u16.to_be_bytes());
        resized.extend_from_slice(&0x0000_0001u32.to_be_bytes());
        stream.write_all(&resized).unwrap();
        stream.flush().unwrap();
    });

    let stop = AtomicBool::new(false);
    let mut client = RfbClient::connect(addr, &stop).unwrap();
    assert!(!client.supports_extended_desktop_size());

    // Before -308 announcement, SetDesktopSize is suppressed.
    assert!(!client.send_set_desktop_size(1280, 720).unwrap());

    let ev = client.poll_server_message(&stop).unwrap();
    assert_eq!(ev, ServerEvent::Ignored);
    assert!(client.supports_extended_desktop_size());
    assert_eq!(client.primary_screen_id(), 0x1234_5678);
    assert_eq!(client.primary_screen_flags(), 0x0000_0001);
    assert_eq!((client.width(), client.height()), (800, 600));

    // 1285x723 rounds down to 1280x720; duplicate 1280x720 is dropped.
    assert!(client.send_set_desktop_size(1285, 723).unwrap());
    assert!(!client.send_set_desktop_size(1280, 720).unwrap());

    let ev2 = client.poll_server_message(&stop).unwrap();
    assert_eq!(ev2, ServerEvent::DesktopResized);
    assert_eq!((client.width(), client.height()), (1280, 720));
    assert_eq!(client.framebuffer().len(), 1280 * 720 * 4);

    server.join().unwrap();
}

#[test]
fn set_desktop_size_wire_format_and_normalization() {
    assert_eq!(normalize_desktop_size(320, 200), (640, 400));
    assert_eq!(normalize_desktop_size(5000, 3000), (3840, 2160));
    assert_eq!(normalize_desktop_size(1366, 768), (1360, 768));

    let msg = encode_set_desktop_size(1280, 720, 0x0102_0304, 0x0A0B_0C0D);
    assert_eq!(
        msg,
        [
            251, 0, // msg type + padding
            0x05, 0x00, // width 1280
            0x02, 0xD0, // height 720
            1, 0, // 1 screen + padding
            0x01, 0x02, 0x03, 0x04, // screen id
            0, 0, 0, 0, // x = 0, y = 0
            0x05, 0x00, // width 1280
            0x02, 0xD0, // height 720
            0x0A, 0x0B, 0x0C, 0x0D, // screen flags
        ]
    );
}

#[test]
fn cut_text_encoding_normalizes_crlf_maps_non_latin1_and_truncates() {
    let encoded = encode_client_cut_text("hola\r\ncafé ñ € 😀");
    assert_eq!(&encoded[0..4], &[MSG_CLIENT_CUT_TEXT, 0, 0, 0]);
    let expected: &[u8] = b"hola\ncaf\xE9 \xF1 ? ?";
    assert_eq!(
        u32::from_be_bytes([encoded[4], encoded[5], encoded[6], encoded[7]]) as usize,
        expected.len()
    );
    assert_eq!(&encoded[8..], expected);

    let huge = "a".repeat(MAX_CLIPBOARD_TEXT_LEN + 128);
    let truncated = encode_client_cut_text(&huge);
    let len = u32::from_be_bytes([truncated[4], truncated[5], truncated[6], truncated[7]]);
    assert_eq!(len as usize, MAX_CLIPBOARD_TEXT_LEN);
    assert_eq!(truncated.len(), 8 + MAX_CLIPBOARD_TEXT_LEN);
}

#[test]
fn server_cut_text_drains_oversized_payload_and_rejects_invalid_length() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();

        stream.write_all(b"RFB 003.008\n").unwrap();
        let mut buf = [0u8; 12];
        stream.read_exact(&mut buf).unwrap();
        stream.write_all(&[1, 1]).unwrap();
        let mut chosen = [0u8; 1];
        stream.read_exact(&mut chosen).unwrap();
        stream.write_all(&0u32.to_be_bytes()).unwrap();
        let mut init_c = [0u8; 1];
        stream.read_exact(&mut init_c).unwrap();

        let mut init = Vec::new();
        init.extend_from_slice(&4u16.to_be_bytes());
        init.extend_from_slice(&4u16.to_be_bytes());
        init.extend_from_slice(&[0u8; 16]);
        init.extend_from_slice(&4u32.to_be_bytes());
        init.extend_from_slice(b"qemu");
        stream.write_all(&init).unwrap();

        let mut pf = [0u8; 20];
        stream.read_exact(&mut pf).unwrap();
        let mut enc_hdr = [0u8; 4];
        stream.read_exact(&mut enc_hdr).unwrap();
        let count = u16::from_be_bytes([enc_hdr[2], enc_hdr[3]]) as usize;
        let mut encs = vec![0u8; count * 4];
        stream.read_exact(&mut encs).unwrap();

        // 1) Oversized (MAX_CLIPBOARD_TEXT_LEN + 64) must be drained without desync.
        let oversized_len = MAX_CLIPBOARD_TEXT_LEN + 64;
        let mut hdr = vec![SERVER_MSG_SERVER_CUT_TEXT, 0, 0, 0];
        hdr.extend_from_slice(&(oversized_len as u32).to_be_bytes());
        stream.write_all(&hdr).unwrap();
        let chunk = [b'x'; 8192];
        let mut rem = oversized_len;
        while rem > 0 {
            let n = rem.min(chunk.len());
            stream.write_all(&chunk[..n]).unwrap();
            rem -= n;
        }

        // 2) Immediately follow with valid Latin-1 ServerCutText to prove stream stayed synced.
        let ok_bytes: &[u8] = b"ok \xF1";
        let mut ok_msg = vec![SERVER_MSG_SERVER_CUT_TEXT, 0, 0, 0];
        ok_msg.extend_from_slice(&(ok_bytes.len() as u32).to_be_bytes());
        ok_msg.extend_from_slice(ok_bytes);
        stream.write_all(&ok_msg).unwrap();

        // 3) Invalid length (> MAX_CUT_TEXT_LEN) must return InvalidCutTextLength.
        let mut bad_msg = vec![SERVER_MSG_SERVER_CUT_TEXT, 0, 0, 0];
        bad_msg.extend_from_slice(&(MAX_CUT_TEXT_LEN + 1).to_be_bytes());
        stream.write_all(&bad_msg).unwrap();
        stream.flush().unwrap();
    });

    let stop = AtomicBool::new(false);
    let mut client = RfbClient::connect(addr, &stop).unwrap();

    assert_eq!(
        client.poll_server_message(&stop).unwrap(),
        ServerEvent::Ignored
    );
    assert_eq!(
        client.poll_server_message(&stop).unwrap(),
        ServerEvent::ServerCutText("ok ñ".to_string())
    );
    let err = client.poll_server_message(&stop).unwrap_err();
    assert!(matches!(
        err,
        DisplayError::InvalidCutTextLength(len) if len == MAX_CUT_TEXT_LEN + 1
    ));

    server.join().unwrap();
}

#[test]
fn extended_clipboard_rejects_corrupt_payload_zip_bomb_and_keeps_stream_synced() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();

        stream.write_all(b"RFB 003.008\n").unwrap();
        let mut buf = [0u8; 12];
        stream.read_exact(&mut buf).unwrap();
        stream.write_all(&[1, 1]).unwrap();
        let mut chosen = [0u8; 1];
        stream.read_exact(&mut chosen).unwrap();
        stream.write_all(&0u32.to_be_bytes()).unwrap();
        let mut init_c = [0u8; 1];
        stream.read_exact(&mut init_c).unwrap();

        let mut init = Vec::new();
        init.extend_from_slice(&4u16.to_be_bytes());
        init.extend_from_slice(&4u16.to_be_bytes());
        init.extend_from_slice(&[0u8; 16]);
        init.extend_from_slice(&4u32.to_be_bytes());
        init.extend_from_slice(b"qemu");
        stream.write_all(&init).unwrap();

        let mut pf = [0u8; 20];
        stream.read_exact(&mut pf).unwrap();
        let mut enc_hdr = [0u8; 4];
        stream.read_exact(&mut enc_hdr).unwrap();
        let count = u16::from_be_bytes([enc_hdr[2], enc_hdr[3]]) as usize;
        let mut encs = Vec::with_capacity(count);
        for _ in 0..count {
            let mut e = [0u8; 4];
            stream.read_exact(&mut e).unwrap();
            encs.push(i32::from_be_bytes(e));
        }
        assert!(
            encs.contains(&ENCODING_EXTENDED_CLIPBOARD),
            "client must advertise 0xC0A1E5CE"
        );

        let send_ext = |s: &mut TcpStream, flags: u32, payload: &[u8]| {
            let ext_len = (4 + payload.len()) as i32;
            let mut msg = Vec::with_capacity(8 + 4 + payload.len());
            msg.extend_from_slice(&[SERVER_MSG_SERVER_CUT_TEXT, 0, 0, 0]);
            msg.extend_from_slice(&(-ext_len).to_be_bytes());
            msg.extend_from_slice(&flags.to_be_bytes());
            msg.extend_from_slice(payload);
            s.write_all(&msg).unwrap();
        };

        // 1) Corrupt zlib payload must be ignored without closing stream.
        send_ext(
            &mut stream,
            CLIPBOARD_PROVIDE | CLIPBOARD_TEXT,
            b"not-zlib!",
        );

        // 2) Zip bomb (> MAX_CLIPBOARD_TEXT_LEN decompressed) must be rejected cleanly.
        let bomb_len = MAX_CLIPBOARD_TEXT_LEN + 65_536;
        let mut bomb_raw = Vec::with_capacity(4 + bomb_len);
        bomb_raw.extend_from_slice(&(bomb_len as u32).to_be_bytes());
        bomb_raw.resize(4 + bomb_len, b'A');
        let mut bomb_enc = ZlibEncoder::new(Vec::new(), Compression::best());
        bomb_enc.write_all(&bomb_raw).unwrap();
        let bomb_compressed = bomb_enc.finish().unwrap();
        send_ext(
            &mut stream,
            CLIPBOARD_PROVIDE | CLIPBOARD_TEXT,
            &bomb_compressed,
        );

        // 3) Valid UTF-8 PROVIDE message right after proves stream stayed synced.
        let ok_text = "sync ok €";
        let mut ok_raw = Vec::with_capacity(4 + ok_text.len());
        ok_raw.extend_from_slice(&(ok_text.len() as u32).to_be_bytes());
        ok_raw.extend_from_slice(ok_text.as_bytes());
        let mut ok_enc = ZlibEncoder::new(Vec::new(), Compression::default());
        ok_enc.write_all(&ok_raw).unwrap();
        let ok_compressed = ok_enc.finish().unwrap();
        send_ext(
            &mut stream,
            CLIPBOARD_PROVIDE | CLIPBOARD_TEXT,
            &ok_compressed,
        );

        // 4) Invalid negative extended length (< 4) must return InvalidCutTextLength.
        let mut bad_msg = vec![SERVER_MSG_SERVER_CUT_TEXT, 0, 0, 0];
        bad_msg.extend_from_slice(&(-2i32).to_be_bytes());
        stream.write_all(&bad_msg).unwrap();
        stream.flush().unwrap();
    });

    let stop = AtomicBool::new(false);
    let mut client = RfbClient::connect(addr, &stop).unwrap();

    assert_eq!(
        client.poll_server_message(&stop).unwrap(),
        ServerEvent::Ignored
    );
    assert_eq!(
        client.poll_server_message(&stop).unwrap(),
        ServerEvent::Ignored
    );
    assert_eq!(
        client.poll_server_message(&stop).unwrap(),
        ServerEvent::ServerCutText("sync ok €".to_string())
    );
    let err = client.poll_server_message(&stop).unwrap_err();
    assert!(matches!(err, DisplayError::InvalidCutTextLength(2)));

    server.join().unwrap();
}

# Beiying Phase 1 USB capture fixtures

Linux usbmon captures (`LINKTYPE_USB_LINUX_MMAPPED`) of the vendor WebHID
configurator (`demo.hubx.pro` in Chromium) talking to a wired Akko TAC75 HE
(`38ee:0016`, firmware v108). `tests/replay.rs` reads them directly; "Frame N"
anywhere in the crate is the Wireshark frame number in these files.

Each fixture was trimmed from a larger capture the contributor holds, keeping
the device descriptors, a `0x82 0x01` handshake and the exchange of interest.
The original submission's notes on those larger captures, including traffic
for later phases (lighting notifications, deadzone writes), are in this
file's git history.

| Capture | Vendor-tool action (contributor's label) | Request / reply frames | Reply payload |
| --- | --- | --- | --- |
| `beiying-connect` | Connect | 7 / 9: `0x82 0x01` | UUID `11 00 00 00 00 59` |
| | | 11 / 13: `0x82 0x02` | `08 01` (length byte 0), firmware `0x0108`, equal to `bcdDevice` in Frame 1 |
| | | 15–41: `0x82 03/04/06/08/09/0F`, `0x84 0x11` | not decoded |
| `get-polling-rate` | Basic settings page showing 4000 Hz | 15 / 17: `0x84 0x17` | code `05` |
| `get-polling-rate-codes` | One read after each rate was set, 125 to 8000 Hz | 9 / 11, then every 12 frames up to 81 / 83 | codes `03 02 01 00 06 05 04` for 125, 250, 500, 1000, 2000, 4000, 8000 Hz |
| `get-profile` | Profile 1 active | 11 / 13: `0x90 0x00` | `00` (length byte 0) |
| `get-profile-p2` | After switching to profile 2 | 9 / 11: `0x90 0x00` | `01` (length byte 0) |
| `get-debounce` | Debounce query | 11 / 13: `0x84 0x1E` | length 0, no payload |
| `get-sleep-time` | Sleep-timeout query | 11 / 13: `0x84 0x13` | length 2, `00 b4`, not decoded |

The board's owner reports that the vendor tool offers no debounce or sleep
timer setting for this wired board. The captures neither confirm nor rule
that out, so both getters stay `NotSupported` until a reply is decoded.

`tshark-dumps.tar.xz` holds the full `tshark -V -x` renderings first submitted
alongside the captures. They are derived data; this reproduces each byte for
byte:

    TZ=America/Sao_Paulo tshark -V -x -r beiying-connect.pcapng

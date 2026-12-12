# Beiying: Phase 1 Capture and Evidence Guide

This guide describes how to collect reproducible evidence for Phase 1 of
`docs/BACKENDS.md`. It does not document an inferred protocol: every wire byte
must come from captures of the vendor tool and be confirmed by a hardware
transcript on the real keyboard.

## Deliverables

The maintainer requires two distinct pieces of evidence:

1. **Original USB capture** (`.pcapng`) of the vendor tool performing the
   handshake and each read query.
2. **Hardware transcript** showing the output of the `iot_driver` commands
   enabled by the phase.

UI screenshots alone do not replace the USB capture or the hardware transcript.
Do not invent bytes, field names, or values that are not visible in the
evidence. Do not run write, save, apply, reset, or calibrate commands during
read-only capture collection.

## Operations to Capture

Use the official Beiying vendor tool and record a separate capture for each
action, starting with the keyboard connected. Do not use the RongYuan utility:
USB VID/PID can be shared across different protocols.

| Suggested file | Action in vendor tool | Expected evidence |
| --- | --- | --- |
| `connect.pcapng` | Open/connect to the keyboard | Full handshake |
| `get-version.pcapng` | Query firmware version | Request and reply |
| `get-profile.pcapng` | Query active profile | Request and reply |
| `get-polling-rate.pcapng` | Query polling rate | Request and reply |
| `get-debounce.pcapng` | Query debounce | Request and reply |
| `get-sleep-time.pcapng` | Query sleep timeout | Request and reply |

Run each available query once and stop capturing immediately afterward to keep
unrelated USB traffic minimal. Record the tool name and version, device model
string shown by the program, firmware version, and host operating system. A
getter is implemented only once its reply is decoded from captures; until
then it stays `NotSupported`, and a neighbouring setting (Hall-effect
deadzone, LED timeout) is never substituted for it.

## Windows: Wireshark with USBPcap (recommended)

Install Wireshark with the USBPcap component and open an Administrator
terminal. Installation paths vary; use the actual path to `USBPcapCMD.exe` and
create a capture directory outside the repository:

```powershell
New-Item -ItemType Directory -Force C:\beiying-captures
& 'C:\Program Files\USBPcap\USBPcapCMD.exe' --help
& 'C:\Program Files\USBPcap\USBPcapCMD.exe' --devices
```

If `--devices` is unavailable in the installed version, run `USBPcapCMD.exe`
without arguments and follow the interactive root-hub prompt. Choose the root
hub to which the keyboard is attached and confirm the capture flags with
`--help` (typically `-d` for the USBPcap device and `-o` for the output file).
Example (replace `USBPcap1` with the listed device):

```powershell
& 'C:\Program Files\USBPcap\USBPcapCMD.exe' -d '\\.\USBPcap1' -o 'C:\beiying-captures\connect.pcap'
```

Once capturing starts, perform only the single action from the table and press
`Ctrl+C` in the terminal. Repeat with the next filename. Open each capture in
Wireshark and save a **pcapng** copy (`File > Save As`, format
`Wireshark/... - pcapng`), while preserving the original `.pcap` if USBPcap
produced that format.

The replay tests currently read Linux usbmon captures only
(`LINKTYPE_USB_LINUX_MMAPPED`); a USBPcap capture from Windows needs a small
reader addition in `tests/replay.rs` before it can serve as a fixture.

The capture may contain traffic from other devices on the same bus; in
the trimmed evidence copy, retain only the keyboard frames and complete
transaction exchange without altering or discarding the original capture.

## Linux: Alternative with `usbmon` and `tshark`

USBPcap on Windows is often simpler when running a Windows vendor utility. When
using the vendor web configurator on Linux, `usbmon` captures software-level
URBs (note that `usbmon` records host-controller URBs rather than electrical
bus traces):

```bash
sudo modprobe usbmon
tshark -D
```

Identify the `usbmonN` interface for the keyboard's USB bus and start a
separate capture per operation (press `Ctrl+C` to stop):

```bash
sudo tshark -i usbmonN -w /tmp/connect.pcapng
```

Perform only the single operation in the tool and press `Ctrl+C`. Inspect
submission and completion URBs in Wireshark (`tshark -r /tmp/connect.pcapng -V -x`
prints them), and never check in unfiltered bus captures containing other USB
devices.

## Repository Layout

Check trimmed, single-operation fixtures into:

```text
iot_driver_linux/monsgeek-beiying/tests/fixtures/
```

Check in the `.pcapng` for each captured operation; the replay tests read it
directly, so no text rendering is needed. Keep large raw
captures outside the repository and document where they were stored and how the
fixtures were trimmed. Each fixture must retain the necessary connect
handshake and complete request/reply exchange with frame numbers, direction,
timestamps, and full hex bytes—never hand-edited or synthetic bytes.

Check fixture sizes before adding them:

```bash
du -h /path/to/beiying-captures/*
```

Fixtures must drive replay tests against the real backend implementation so
both outgoing request bytes and parsed values are verified continuously in CI.

## Real-Hardware Transcript

After implementing the Phase 1 queries, run the Phase 1 CLI commands on the
connected keyboard and capture both stdout and stderr:

```bash
{
  iot_driver info
  iot_driver profile
  iot_driver rate
  iot_driver debounce
  iot_driver sleep
} 2>&1 | tee /tmp/beiying-phase1-terminal.txt
```

Use the locally built binary and the CLI syntax from the local checkout; pass
`--device <id>` when required. Record the keyboard model, firmware version, OS,
and local checkout branch/commit alongside the transcript.

## Status

Phase 1 (`get_version`, `get_profile`, `get_polling_rate`) is implemented in
`iot_driver_linux/monsgeek-beiying`; `tests/fixtures/README.md` there lists
each capture and what it shows. Debounce (`0x84 0x1E`, empty reply) and sleep
timeout (`0x84 0x13`, `00 b4`) are captured but not decoded.

Known gap: `iot_driver list` probes devices with a RongYuan request, which
discovery does not send to a Beiying board, so `list` shows it as not
responding even though the other commands work.

## Tool References

- Wireshark USB capture and `usbmon`: <https://wiki.wireshark.org/CaptureSetup/USB>
- TShark flags (`-D`, `-i`, `-w`, `-r`, `-V`, `-x`):
  <https://www.wireshark.org/docs/man-pages/tshark.html>
- USBPcap tour and Windows usage: <https://desowin.org/usbpcap/tour.html>
- USBPcap source and documentation: <https://github.com/desowin/usbpcap>

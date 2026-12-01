# ptzcam-mcp CLI QA gate report

QA gate for the native CLI added in 49881a4 and documented in 6c17a5d.
Model: DeepSeek CC, which resolves to the registered slug
deepseek-v4.1-CC-flash ([model."deepseek-v4.1-CC-flash"] in the operator's
config.toml). Branch: main; the code under test is at
6c17a5d406b86e1fcec9db6f676b15698c730293, and the report itself was committed
at d6de1d9 and extended after the live motion test described below.
Binary under test: bin/ptzcam-mcp, ELF 64-bit x86-64, size 4004240 bytes,
mtime 2026-12-01 09:25:33 +0100, --version prints ptzcam-mcp 0.1.1. The binary
is newer than every source file it was built from (src/main.rs 09:21:44,
src/cli.rs 09:24:31, src/lib.rs 09:17:50). A second binary already present in
the tree, target/debug/ptzcam-mcp (mtime 10:28:23), prints byte-identical help
for the top level and for all 15 subcommands, so the documented surface is
stable across the two builds. The HEAD commit after that build, 6c17a5d,
changes only skills/ptzcam-mcp/SKILL.md, which this gate read as documentation.

Scope of this gate: every command the in-repo skills document (skills/ptzcam-mcp
and skills/ptzcam-calibrate), the binary's own --help surface, the read-only
runtime commands, the no-subcommand stdio path, plus one live V4L2 motion test
that was added after the first pass. The live VISCA path could not be exercised
on hardware because the account has no access to the serial node; that surface
is recorded as BLOCKED with the evidence. No source file was modified;
git diff over src, Cargo.toml, Cargo.lock, skills, README.md, tests, and
docs/SETUP.md is empty at the end of the run.

Method notes. The camera was moved exactly once, deliberately, as a live
motion test added after the first pass of this gate, and it was returned to the
position it started in; that test is recorded under COMMAND live V4L2 motion
below and its read-backs are the only movement evidence with real hardware
behind it. Apart from that test, movement commands were exercised through paths
that fail before a write, through the loopback VISCA-over-IP mock described
below, or through ptzcam-calibrate-probe, whose whole documented contract is
"move one control, then return to the origin". Two probe calls were made (pan
direction -1 and zoom direction +1) and both reported a return to the recorded
start.

Two V4L2 control writes occurred on the position device outside the motion
test, and neither moved an axis. The first was a test command,
ptzcam-v4l2-move --pan-speed 0 --pan 0; --pan 0 re-wrote Pan with its own
current value, and the speed write moved Pan, Speed off the value the camera
held at that moment. The second was the restore pass,
ptzcam-v4l2-move --pan-speed 0 --tilt-speed 4, which set Pan, Speed to 0 and
Tilt, Speed to 4. The earliest VIDIOC_G_CTRL read of this session, taken before
any write from this gate, returned pan_speed=0 and tilt_speed=4, and the final
read after the motion test is identical: pan_speed=0, tilt_speed=4 against a
control range of 0..=4 with driver default 1. One caveat is recorded rather
than hidden: the read just before that restore returned pan_speed=4, which does
not match the value read earlier in the same session, and the cause was not
established. The restore targeted the first observed values because those are
the only ones this gate has evidence for as the pre-test state; if the control
had in fact drifted to 4, the restore puts it back to 0 instead. The position
was read after every step: pan 0, tilt 0, zoom 100 before the motion test and
again after its restore.

Tooling used for read-only device reads: a one-shot Python ioctl probe
(VIDIOC_G_CTRL and VIDIOC_QUERY_EXT_CTRL) and ptzcam-mcp ptzcam-v4l2-status.
v4l2-ctl is not installed on this machine. Two loopback mock servers in /tmp
(a normal responder and a fault injector) exercised the documented --transport
ip path with no hardware attached; both were stopped and their scratch files
deleted before this report was written.

COMMAND --help
PASS. `./bin/ptzcam-mcp --help` exits 0 and prints a Commands list of 15
ptzcam-* subcommands plus clap's help entry. `./bin/ptzcam-mcp -h` exits 0 and
prints the same list in short form. `./bin/ptzcam-mcp help` exits 0 and prints
the long help. `./bin/ptzcam-mcp help nosuch` exits 2 with
"error: unrecognized subcommand 'nosuch'". Count check:
`./bin/ptzcam-mcp --help | grep -c '^  ptzcam-'` prints 15, which is the number
the skill's Verification section requires, and matches 15 #[tool(...)]
handlers found by grep in src/lib.rs.

COMMAND --version
PASS. `./bin/ptzcam-mcp --version` and `-V` both exit 0 and print
"ptzcam-mcp 0.1.1", matching [package] version 0.1.1 in Cargo.toml.

COMMAND ptzcam-status
PASS. `./bin/ptzcam-mcp ptzcam-status` exits 0 and prints one JSON object with
v4l2_device /dev/video2, v4l2_open_error null, position {pan 0, tilt 0, zoom
100}, ranges {pan -612000..612000, tilt -324000..324000, zoom 5..750},
serial_port /dev/ttyUSB0, serial_baud 9600, serial_port_exists true, visca_ip
null. The same command with PTZCAM_V4L2_DEVICE=/dev/does-not-exist exits 0 and
reports v4l2_open_error "open /dev/does-not-exist: No such file or directory
(os error 2)" with null position and ranges, which is the documented normal
field behaviour. PTZCAM_SERIAL_PORT, PTZCAM_SERIAL_BAUD, PTZCAM_IP_HOST and
PTZCAM_IP_PORT were each set in turn and the reply reflected the new value
(serial_port "/dev/qa-nonexistent" with serial_port_exists false, baud 19200,
visca_ip "192.0.2.10:52382"; with only PTZCAM_IP_HOST set, "192.0.2.10:52381",
the documented default port).

COMMAND ptzcam-v4l2-status
PASS. Exits 0 and prints device, position, and ranges; `jq -e '.device and
.position and .ranges and (has("error")|not)'` exits 0, which is the exact
acceptance the skill's Verification section states. With a missing device it
exits 1 and prints a top-level error object plus the summary line on stderr,
as documented. The position was read before and after the whole gate and
returns the same values, pan 0, tilt 0, zoom 100; the live motion test in the
next section moved it deliberately and restored it.

COMMAND ptzcam-v4l2-move
PASS. --help lists --pan, --tilt, --zoom, --pan-speed, --tilt-speed with the
values the skill documents; negative values parse without a -- guard
(`--pan -612000 --tilt -324000` reaches the handler and fails only at the
device open). With no axis flags it performs a read-only round trip and exits
0. With a missing device it exits 1 with the documented
"open /dev/videoN: ..." error. Documented gap: the help says pan and tilt
speed are 1..=24, but this camera's V4L2 Pan, Speed and Tilt, Speed controls
report min 0, max 4, step 1, default 1 (read with VIDIOC_QUERY_EXT_CTRL), and
the binary passes the requested value straight through (src/v4l2.rs:237-242)
without querying or clamping the speed range. That was observed directly: a
--pan-speed 0 request left Pan, Speed at 0 and a --tilt-speed 4 request left
Tilt, Speed at 4, both accepted silently by a control whose range is 0..=4, so
the documented 1..=24 range does not describe this device. No pan or tilt
position was commanded by those speed writes, so their motor effect is
untested; the position path itself is covered by the live motion test below.

COMMAND live V4L2 motion
PASS. This is the one surface with real hardware behind it, run after the
first pass at the operator's request. Command sequence and output, all through
<project-root>/bin/ptzcam-mcp, the absolute path that resolves to the same
binary tested above:

- ptzcam-v4l2-status before: position {"pan":0,"tilt":0,"zoom":100}
  (12:33:02 +01:00).
- ptzcam-v4l2-move --pan 20000: exits 0, {"ok":true,
  "position":{"pan":20000,"tilt":0,"zoom":100}} (12:33:05).
- ptzcam-v4l2-status after the move: {"device":"/dev/video2",
  "position":{"pan":20000,"tilt":0,"zoom":100},
  "ranges":{"pan":{"max":612000,"min":-612000},
  "tilt":{"max":324000,"min":-324000},"zoom":{"max":750,"min":5}}}
  (12:33:13).
- ptzcam-v4l2-move --pan 0 --tilt 0: exits 0, {"ok":true,
  "position":{"pan":0,"tilt":0,"zoom":100}} (12:33:16).
- ptzcam-v4l2-status after the restore: pan 0, tilt 0, zoom 100 (12:33:22),
  and unchanged on a second read two seconds later.

The PASS is based on the read-back, not on the exit status: the independent
ptzcam-v4l2-status read returned pan 20000 after the move, so the position
control actually changed, and tilt and zoom were untouched by a pan-only
command. The restore moved it back to the pre-test pan 0, tilt 0, and the
position is back to the state this gate found. During the motion the
calibrate-probe path was not used and no VISCA frame was sent.

COMMAND ptzcam-visca-inquiry (live serial)
BLOCKED. The live VISCA path cannot be tested in this environment. The
requested check, `ptzcam-mcp ptzcam-visca-inquiry --kind power`, exits 1 and
prints {"error":"open serial port /dev/ttyUSB0"} with
"Error: the tool reported an error" on stderr. The cause is permissions, not
the binary: the account holds neither the dialout group nor an ACL entry on
the node, and both the read and the write access tests on /dev/ttyUSB0 fail.
The same command is the skill's own failure row for a missing or unpermitted
port, and the skill's note that this needs dialout membership is confirmed
here.

Consequence for the rest of this surface: no VISCA frame can be sent or
received on real hardware from this account, so every VISCA command's live
behaviour is unverified. The command-line parsing, frame construction and
response parsing for all of them are still covered by the loopback IP mocks
recorded under their own COMMAND entries, and by the 39 unit tests, but that is
synthetic. The check that would settle the real path is a session with dialout
membership, then `ptzcam-mcp ptzcam-visca-inquiry --kind power`. BLOCKED is not
a PASS and does not count toward the verdict; it is recorded here so the
unverified area is explicit rather than silently absent.

COMMAND ptzcam-visca-inquiry
PASS. --help lists --kind power, zoom, pan_tilt, version plus --address and
--transport with their documented defaults, and --kind is required (exit 2
when omitted). All four kinds were answered by the loopback IP mock and parsed
correctly: power {"power":true} with raw_hex 02, zoom {"zoom":100} with
raw_hex 00000604, pan_tilt {"pan":100,"tilt":200} with raw_hex
0064000000c80000, version {} with raw_hex 0001. The mock log shows the
expected inquiry frames on the wire, 81090400, 81090447, 81090612 and
81090002. Against the real serial port every kind exits 1 with
"open serial port /dev/ttyUSB0"; that is the environment block recorded under
COMMAND ptzcam-visca-inquiry (live serial) above, and the string is the
skill's documented failure row rather than a binary defect. A bad kind exits 1
with "unknown inquiry kind 'bogus'; use power, zoom, pan_tilt or version".

COMMAND ptzcam-visca-pan-tilt
PASS. --help shows --pan and --tilt required, --mode default absolute,
--pan-speed and --tilt-speed default 12, --address 1..=7, --transport.
--pan 40000 is rejected by clap as outside -32768..=32767 (exit 2), matching
the documented 16-bit signed range. Against the mock, mode relative at
--pan 1000 --tilt 500 sent 810106030c0c03e801f4 (0x03 = relative, speeds 12
and 12) and mode absolute with --pan-speed 24 --tilt-speed 1 sent
810106021801fc1801f4 (0x02 = absolute), so both modes and both speeds are on
the wire as documented. Both returned the mock's pan/tilt read-back 100/200.

COMMAND ptzcam-visca-zoom
PASS. --help lists --mode required with absolute, tele, wide, stop and --zoom
for absolute. Against the mock, tele sent 8101040702, wide sent 8101040703,
stop sent 8101040700, absolute --zoom 16383 sent 8101044700003f0f0f, --zoom
1048575 sent 81010447000f, and --zoom 1048576 sent 810104470000000000, which
confirms the documented 20-bit mask (`z & 0xFFFFF` at src/lib.rs:430) and the
documented nibble packing. Missing --zoom in absolute mode exits 1 with "mode
'absolute' requires a zoom value"; an unknown mode exits 1 with the documented
"unknown mode ...". Note for the docs: values above 1048575 are masked
silently rather than rejected.

COMMAND ptzcam-visca-focus
PASS. --help lists --action required with far, near, stop, auto, manual,
absolute and --focus for absolute. All six actions ran against the mock and
returned ok: true; the mock log shows 8101040802 (far), 8101040803 (near),
8101040800 (stop), 8101043802 (auto), 8101043803 (manual) and
810104480000120304 (absolute 4660, the same 20-bit packing). Missing --focus
in absolute mode exits 1 with "action 'absolute' requires a focus value"; a
bad action exits 1 with the documented "unknown action ..." text.

COMMAND ptzcam-visca-home
PASS. --help lists only --address and --transport. Against the mock it exits 0
with ok true, and the log shows 81010604, the documented pan-tilt home frame.
Against the real serial port it exits 1 with the documented
"open serial port /dev/ttyUSB0" row.

COMMAND ptzcam-visca-reset
PASS. Same shape as home. The mock log shows 81010605, matching the reset
builder at src/visca.rs:168. Serial path exits 1 with the documented serial
open failure.

COMMAND ptzcam-visca-preset
FAIL. The flags, defaults and values are right: --help shows --op and --preset
both required, preset 0..=255, --address 1..=7, --transport; set, recall and
clear all ran against the mock and logged 8101043f01000001,
8101043f02000001 and 8101043f030000ff respectively; --preset 999 and 256 are
rejected as outside 0..=255 with exit 2. The failure is documentation, not
behaviour: the skill's Remote vocabulary row
(skills/ptzcam-mcp/SKILL.md:135) documents the preset button as
`bin/ptzcam-mcp ptzcam-visca-preset --op set` / `recall`, and running exactly
that command exits 2 with "error: the following required arguments were not
provided: --preset <PRESET>". A reader following the remote table, which is
the section an agent uses to translate a button press, gets a usage error.
The Procedure step at skills/ptzcam-mcp/SKILL.md:36 and the arguments table
at line 66 both do pass --preset, so the defect is confined to the Remote
vocabulary table.

COMMAND ptzcam-visca-power
PASS. --help shows --action optional with status as the default, plus address
and transport. With no --action against the mock it sent 81090400 and reported
power_on true, confirming status is the default action. on and off sent
8101040002 and 8101040003. A bad action exits 1 with the documented
"unknown action 'on, off or status'" message. Serial path exits 1 with the
documented serial open failure.

COMMAND ptzcam-visca-raw
FAIL. Frame handling matches the skill's explanation: --frame 010604 produces
tx_hex 81010604ff (address byte plus the 0xFF terminator, src/visca.rs:31-37),
whitespace is stripped ("01 06 04" also produces 81010604ff), --address 3
sends 83..., and --address 0 and 9 are clamped by `0x80 | device.clamp(1, 7)`
to 81... and 87.... Boundary and error handling
are as documented: 810 (odd digits), zz (non-hex), an empty frame and a
17-byte frame all exit 1 with the four documented messages, and a 16-byte
frame is accepted. The 1..=16-byte limit is counted after hex decoding, so
--frame 1000ff5500 is accepted and transmitted as 811000ff5500ff with the
embedded 0xFF intact on the wire; the limit is on bytes of payload, which is
what the skill says. The failure is the help text itself: the --frame help line
reads `Hex frame, e.g. "81010604" for pan-tilt home`, and the tool description
repeats `Example: '81010604' sends pan-tilt home`. Run literally against the
mock, --frame 81010604 produces tx_hex 8181010604ff, which sends the address
byte twice, exactly the defect the skill warns about at
skills/ptzcam-mcp/SKILL.md:73-76. Help and schema are the first thing a reader
sees, so the example should be 010604.

COMMAND ptzcam-visca-drive
PASS. --help lists --direction required, --pan-speed and --tilt-speed default
12, --duration-ms default 300 capped at 5000, address and transport. All nine
documented directions ran against the mock, and a byte-level socket log of the
client's writes shows two frames per call. The drive frame carries the
expected direction byte: 810106010c0c01ff up, 810106010c0c02ff down,
810106010c0c04ff left, 810106010c0c08ff right, 810106010c0c05ff upleft,
810106010c0c09ff upright, 810106010c0c06ff downleft, 810106010c0c0aff
downright and 810106010c0c00ff stop, with 0c 0c as the default speeds. The
second frame is the automatic stop, 81010601000000ff, written after the sleep
even for direction stop, so the documented self-stop is on the wire and not
only in the prose. The cap is enforced in behaviour, not just the help:
--duration-ms 6000 slept about 5170 ms and reported duration_ms 5000, and
--duration-ms 0 reported duration_ms 0 and returned in 168 ms. A bad direction
exits 1 with the documented "unknown direction ..." text.

COMMAND ptzcam-calibrate-probe
PASS. --help shows --control and --direction required with the documented
values, --amount default 100000 pan/tilt and 100 zoom, --speed default 12.
A bad control exits 1 with "unknown control 'bogus'; use pan, tilt or zoom".
On the real camera, pan direction -1 returned start 0, target -100000,
moved_to -100000, returned_to 0; zoom direction +1 returned start 100,
target 200, moved_to 200, returned_to 100. Both are the documented
move-and-return contract, and the position read afterwards is the original
pan 0, tilt 0, zoom 100.

COMMAND ptzcam-move-dir
FAIL. Argument validation is correct: --help lists --direction, --amount,
--speed and --calibration; a missing calibration file, an uncalibrated
direction, an unknown calibration control and malformed JSON each exit 1 with
the documented messages ("read calibration ...: No such file or directory",
"direction 'left' is not calibrated; run the ptzcam-calibrate procedure",
"calibration for 'up' has unknown control 'bogus'", "expected ident at line 1
column 2"); PTZCAM_CALIBRATION is honoured and --calibration overrides it; and
with a complete calibration file the command reaches the V4L2 open. The
failure is a false default in two places. The --help line says
`--amount <AMOUNT> Distance in device units (default 80000 pan/tilt, 50 zoom)`
and skills/ptzcam-mcp/SKILL.md:71 says "default 80000 for every direction",
but the code is `req.amount.unwrap_or(80000)` with no zoom branch
(src/lib.rs:661), and the skill itself contradicts the help at lines 78-80 by
telling the reader to pass --amount 50 for zoom. For zoom_in or zoom_out with
no --amount the target is the current zoom plus or minus 80000, clamped to the
device maximum of 750, so the documented 50-unit nudge becomes a full-range
slam to the end stop. This is a documentation defect with a physical
consequence, which is why it fails here even though the code path matches the
skill's own warning.

COMMAND no-subcommand stdio server
PASS. `timeout 3 ./bin/ptzcam-mcp < <(sleep 4)` exits 124, so the process
waits for MCP input instead of exiting or printing a usage error. A real
handshake works: an initialize request followed by notifications/initialized
and tools/list yields protocolVersion 2025-06-18, serverInfo rmcp 3.1.2, and
exactly 15 tools (ptzcam_status, ptzcam_v4l2_status, ptzcam_v4l2_move,
ptzcam_visca_inquiry, ptzcam_visca_pan_tilt, ptzcam_visca_zoom,
ptzcam_visca_home, ptzcam_visca_preset, ptzcam_visca_power, ptzcam_visca_raw,
ptzcam_visca_drive, ptzcam_visca_focus, ptzcam_visca_reset,
ptzcam_calibrate_probe, ptzcam_move_dir), all with empty stderr and exit 0.
Empty stdin exits 1 with "Error: connection closed: initialize request",
exactly the row the skill documents. The skill's own Verification snippet,
piped the same way, exits 0 and prints a JSON line with result and serverInfo.

COMMAND mcp-call fallback
PASS. `mcp-call ptzcam-mcp --list` exits 0 and lists 15 tools, matching the
stdio list. `mcp-call ptzcam-mcp --describe ptzcam_visca_raw` exits 0 and
prints the schema. `mcp-call ptzcam-mcp ptzcam_v4l2_status '{}'` exits 0 and
returns the same JSON as the CLI. `open-grok mcp list` shows
`ptzcam-mcp: <project-root>/bin/ptzcam-mcp (disabled)`, so the server is
registered and disabled as the guardrails require. Not part of the CLI
surface, but recorded because the skills route through it: mcp-call returns
exit 0 even when the tool's JSON carries a top-level error (checked with
ptzcam_move_dir and no calibration file), so it cannot be used as a shell
success test the way the CLI can.

COMMAND list-cameras
FAIL. The binary has no such subcommand: `./bin/ptzcam-mcp list-cameras` and
`./bin/ptzcam-mcp list-cameras --help` both exit 2 with "error: unrecognized
subcommand 'list-cameras'" and clap's nearest-name tip. The name does not
exist in src, tests, README, docs/SETUP.md or either skill, and
`git log --all -S list-cameras` finds no commit that ever added it. Its only
occurrence in the tree is the handoff plan at ptzcam-mcp-rs-handoff.md:55
("Start with: list-cameras"), a stale instruction from the unit plan whose
numbered FAcTS section also still says "tools: 17", while the shipped binary
has 15. The command the handoff meant is covered above by ptzcam-status and
ptzcam-v4l2-status, both PASS, but the literal name fails and the handoff
needs correcting.

COMMAND v4l2-status
FAIL. The unqualified name used by the task and implied by the handoff's
naming does not exist: `./bin/ptzcam-mcp v4l2-status` exits 2 with
"error: unrecognized subcommand 'v4l2-status'" and the tip "a similar
subcommand exists: 'ptzcam-v4l2-status'". The qualified command
ptzcam-v4l2-status is verified above and passes. The bare form is recorded
here because the gate was asked for it by name, not because any in-repo
document uses it: both skills and the README consistently use the ptzcam-
prefix.

COMMAND every subcommand --help
PASS. All 15 subcommands were run with --help: every one exits 0 and prints
usage, a description, and its options, and each output is byte identical
between bin/ptzcam-mcp and target/debug/ptzcam-mcp. Comparing those outputs
against the skill's Subcommand arguments table
(skills/ptzcam-mcp/SKILL.md:59-71) and README's CLI section: required flags,
accepted values, address and transport defaults, speed defaults of 12, the
duration-ms default and cap, the 16-bit pan/tilt bound, the 0..=255 preset
bound, the calibrate-probe amount defaults, and the 1..=16-byte frame rule all
match. The three mismatches are the ones already recorded: the raw frame
example, the move-dir amount default, and the remote table's preset command.
The calibrate skill's own examples additionally use a bare `ptzcam-mcp`
(no bin/ prefix) and assume it resolves on PATH; on this machine it does not
("ptzcam-mcp: command not found", exit 127), though the file does tell the
reader on the next page to run bin/ptzcam-mcp from the repository. Those
examples are correct once prefixed.

COMMAND documented error rows
PASS. Every failure row that can be reached without a live camera or a live
serial port was reproduced with the documented text and exit status: serial
open failure, missing PTZCAM_IP_HOST, missing calibration file, uncalibrated
direction, unknown calibration control, malformed calibration JSON, the four
"unknown ..." validation messages, both absolute-mode checks, the three hex
checks plus the frame-length check, the missing-device error, and the clap
required-argument error. The two rows the skill marks as taken from source
rather than hardware were reproduced with the fault-injection mock: a server
returning 0x90 0x60 0x02 yields "VISCA error: syntax error" and 0x90 0x60 0x05
yields "VISCA error: command not executable"; a server that accepts and never
replies yields "no VISCA reply within timeout" after 1508 ms, consistent with
the 1500 ms RESPONSE_TIMEOUT constant. Exit statuses were 1 for tool errors
with the JSON on stdout and "Error: the tool reported an error" on stderr, 0
for success, and 2 for clap usage errors, exactly as documented. The
"no VISCA reply" row did not need a working camera, so the skill's note that
it is unverified is now out of date.

Notes outside the CLI gate (not counted in the verdict)

- README.md:39 and README.md:122 say "38 unit tests"; `cargo test --lib`
  reports 39 passed. The count in prose is one low.
- The rule 19 gate it asks for does not exist in this repository: there is no
  tests/qa-gate.sh and no copy of the template, so `bash tests/qa-gate.sh`
  fails with "No such file or directory". Nothing in the in-repo skills or
  README points at it, so no documented command is affected; it is recorded
  because the rule-19 flow cannot be run as written here.
- README.md:43, docs/SETUP.md:15 and build/README all say the canonical
  builder removes target/ after copying the binary; target/debug exists with
  mtime 2026-12-01 10:28, so the tree is not in the state those documents
  describe. It was already present when this gate started and this gate
  neither created nor removed it.
- OSV scan (rule 10, run twice, before and after the gate): 127 packages, 3
  vulnerable packages, 5 advisories, all reachable only through optional
  features or an unused API surface here: RUSTSEC-2026-0457, -0461 and -0462
  in rmcp 3.1.2 need the auth, server-side-http or HTTP-client features, none
  of which Cargo.toml enables (cargo tree -e features shows only base64,
  macros, schemars, server, transport-async-rw, transport-io, uuid);
  RUSTSEC-2026-0386 in tokio 1.53.1 is the AsyncFd I/O-safety advisory, and
  tokio-serial 5.5.0 does construct AsyncFd::new over its serial stream
  (tokio-serial-5.5.0/src/lib.rs:80), so it sits on a path this crate uses
  whenever the serial transport opens; the dangerous pattern needs a
  duplicated descriptor whose number is reused by another resource on the
  same runtime, which this single-port process does not do. RUSTSEC-2026-0543
  in chrono 0.4.45 is an unmaintained-crate advisory with no fixed version.
  Accepted as risk for this push because the gate is documentation-only and
  no dependency changed; a rmcp upgrade to at least 3.9.0 and a tokio bump
  past 1.53.3 should go into the next code unit.
- docs/SETUP.md lists the five PTZCAM_* variables but omits PTZCAM_CALIBRATION,
  which both the skill and the README document.
- docs/SETUP.md:70 tells the reader to verify the registration with
  `open-grok mcp doctor ptzcam-mcp`, and that command exits 1 with "MCP server
  'ptzcam-mcp' not found." while `open-grok mcp list` does list ptzcam-mcp as
  disabled. The same result came from two other registered servers
  (mermaid-mcp, rustdocs) and from --json, so the doctor lookup does not see
  the [mcp_servers.*] tables this config uses; the defect is in the setup
  instruction, not in this project's registration.

Verdict rationale

The live hardware question this gate was extended for is answered: V4L2 pan
motion works, the read-back changed to 20000 and returned to 0, and the one
remaining movement surface, VISCA over the serial dongle, is blocked by
permissions rather than by the binary. Neither changes the verdict. Five
documented surfaces still fail (the preset command in the Remote vocabulary
table, the raw-frame help example, the move-dir zoom default, the nonexistent
list-cameras, and the unqualified v4l2-status), and a BLOCKED surface is by
definition not a PASS, so this report cannot end with an overall PASS. The
motion test PASS does upgrade ptzcam-v4l2-move from "exercised without moving"
to verified on hardware.

verdict: overall FAIL

# IRIS

**3D telemetry replay for the Project Aether flight controller**

![Rust](https://img.shields.io/badge/Rust-2024-303030?style=flat-square)
![Bevy](https://img.shields.io/badge/Bevy-0.20.1-424242?style=flat-square)
![IRIS](https://img.shields.io/badge/IRIS-v3.6-555555?style=flat-square)

IRIS turns a binary flight log into a replay you can pause, orbit and inspect one sensor sample at a time. It reads the same `.bin` file Aether writes to the SD card. No CSV conversion or connected flight controller is required.

If the aircraft appears to roll unexpectedly, pause at the turn. Step back a few records, watch the body axes, then compare the gyro readings with the attitude estimate. The model, route and raw data share one playback clock.

[Quick start](#quick-start) · [Controls](#controls) · [Position estimation](#position-estimation) · [Binary format](#binary-format) · [Development](#development)

## Quick start

Install [Rust and Cargo](https://rustup.rs/) with a current stable toolchain. On Windows, use the MSVC toolchain with the Visual Studio C++ build tools and Windows SDK.

From the directory containing [Cargo.toml](Cargo.toml), launch the viewer and select **File → Open telemetry**.

```sh
cargo run --release
```

You can also pass a log directly. Replace the example path with your own.

```powershell
cargo run --release -- "E:\flight_0049.bin"
```

1. Check the filename in the top bar. Hover over it to see the full path.
2. Open **Telemetry** and confirm the timestamp unit. Aether logs default to milliseconds.
3. Choose the settings below for your recording.
4. Press **Space** to play. Use **Playback → Skip calibration** to jump past leading zero rows without deleting them.

> [!IMPORTANT]
> **Turn off Bench mode for flight logs.** IRIS starts with bench corrections enabled. An aircraft travelling straight at constant velocity can produce the same low-motion readings as a board sitting on a desk.

| Recording | Stationary start | Bench mode |
| --- | --- | --- |
| Desk test with at least six seconds of initial rest | On | On |
| Flight recorded from rest, with six quiet seconds before movement | On | Off |
| Recording started in motion or initial conditions unknown | Off | Inactive |

## Reading the replay

| Pane | What to look for |
| --- | --- |
| **Flight path** | A local 3D position estimate. The circle marks the start, the square marks the end and a vertical line projects the aircraft onto the grid. The caption gives metres per grid cell. |
| **Attitude** | The orientation recorded by Aether’s attitude and heading reference system (AHRS). Choose **View → Attitude axes → Body** to follow the aircraft or **World** to keep a fixed reference. Filled axis tips point towards you and hollow tips point away. |
| **Raw telemetry** | Exact sample time, pitch, yaw, roll and their logged rates. Scroll for timestamps, estimated position, sensor channels, quaternions and error analysis. |
| **Timeline** | Continuous playback time, record index and speed from 0.25× to 8×. Drag to pause and seek. |

The aircraft moves between samples using interpolated position and quaternion orientation. The raw panel shows the selected record, so its elapsed time can differ slightly from the timeline. Duplicate records and all-zero calibration rows remain available for inspection.

### Why a bean?

Bean

To use your own aircraft, choose **Model → Import OBJ**. IRIS centres and scales the geometry for both views. Use **+Y up** and **+X forward**, or adjust **Model heading offset** in 90° steps. This adjustment affects the mesh only. The sensor axes stay aligned with the log.

## Controls

| Input | Action |
| --- | --- |
| `Ctrl+O` | Open an Aether log |
| `Ctrl+R` | Reload the current log and pause at the same playback time |
| `Space` | Play or pause |
| `←` / `→` | Step one record, including repeated timestamps |
| `Shift+←` / `Shift+→` | Jump five seconds |
| `Home` / `End` | Go to the first or last record |
| `F` | Fit the full course and leave Follow mode |
| Drag / scroll over a 3D pane | Orbit / zoom that camera |
| Drag / double-click the divider | Resize the panes / restore the 2:1 split |

**File → Recent logs** remembers six paths for the current session. **View → Follow aircraft** keeps the aircraft centred. **View → Reset attitude view** restores the attitude camera without moving the flight map.

## Position estimation

Aether v1 records attitude and sensor data. **IRIS calculates the trajectory locally.** The log contains no GPS position or independent speed measurement. The displayed speed is the magnitude of estimated velocity, not airspeed.

IRIS rotates accelerometer readings into the world frame using the logged quaternion, subtracts the stationary gravity contribution and integrates twice using the time between records. Under the default +Z convention,

$$
\mathbf{a}_{world} = R(q)\,\mathbf{a}_{body} - [0,0,9.80665]^T
$$

Velocity starts at zero. The integration skips repeated timestamps and intervals longer than 250 ms. A constant acceleration error of just **0.1 m/s²** produces **180 m** of position error in one minute. A convincing attitude replay can therefore coexist with a badly drifting route.

### Corrections and their limits

- **Stationary start** holds the origin for six seconds after the leading zero rows. It allows three seconds for the attitude estimate to settle, then averages the residual acceleration over the next three. If the checks fail, the map reports raw integration.
- **Bench mode** assumes rest when gyro magnitude stays below 0.04 rad/s and gravity-compensated acceleration stays below 0.7 m/s² for at least 0.6 seconds. It sets IMU velocity to zero during those intervals and distributes accumulated velocity error between stops. This uses future samples and can erase real steady motion.
- **Ignore altitude readings** is on by default. Clear it only when `alt_diff` contains reliable altitude in metres, positive upwards. IRIS then uses the change from the initial reading for Z. All-zero or non-finite altitude data triggers IMU fallback. Finite sensor spikes can still distort the result.
- **Inertial position estimate** can be switched off when you only need attitude and sensor analysis.

The map uses equal spatial scale on all three axes. The aircraft is enlarged for visibility. The optional landscape is illustrative and has no geographic reference.

### Diagnosing a suspicious reading

| Symptom | First check |
| --- | --- |
| Playback duration looks wrong by a factor of 1,000 | Switch between milliseconds and microseconds in **Telemetry**. |
| The board is still but Z accelerates rapidly | Inspect **Gravity check** after startup. Verify the quaternion direction and stationary acceleration sign against the firmware. |
| The model points sideways but the body axes look right | Adjust the OBJ heading offset. Leave the recorded quaternion unchanged. |
| The aircraft stops during steady flight | Disable Bench mode and check the active estimator in the map heading. |

**Gyro vs AHRS** integrates angular velocity over up to one second and compares the resulting orientation with the logged quaternion. **Gravity check** compares measured acceleration with the value expected at rest. Motion and vibration affect the residual. Both checks measure internal consistency and require an external reference to establish absolute accuracy.

## Colours

Open **Colours → Edit colours** to preview the palette. **Save** writes [colours.json](colours.json). **Reload** reads manual edits, **Undo edits** restores the last saved or loaded values, and **Reset grey** previews the factory palette.

Each entry is an sRGB triplet with integer channels from 0 to 255. The following excerpt sets the map background, route and attitude indicator.

```json
{
  "map_background": [34, 34, 34],
  "route": [213, 213, 213],
  "axes": [191, 191, 191]
}
```

## Binary format

IRIS reads **AETHER v1** in little-endian byte order. Each file contains one 16-byte header followed by zero or more 88-byte records. The decoder rejects incorrect magic bytes, unsupported versions and incomplete records.

### File header

| Byte offset | Type | Contents |
| ---: | --- | --- |
| 0 | `[u8; 8]` | `AETHER\0\0` |
| 8 | `u32` | Format version, currently `1` |
| 12 | `u32` | Start timestamp in firmware ticks |

### Telemetry record

Offsets restart at zero for each record. Field order follows [the Rust decoder](src/telemetry.rs).

| Byte offset | Type | Fields in storage order | Interpretation |
| ---: | --- | --- | --- |
| 0 | `u32` | `timestamp` | Firmware ticks |
| 4 | `f32 × 3` | `ax, ay, az` | Accelerometer, m/s² |
| 16 | `f32 × 3` | `gx, gy, gz` | Gyroscope, rad/s |
| 28 | `f32 × 3` | `mx, my, mz` | Magnetometer, firmware units |
| 40 | `f32 × 4` | `q0, q1, q2, q3` | Quaternion, scalar first |
| 56 | `f32 × 3` | `roll, pitch, yaw` | Angles, degrees |
| 68 | `f32 × 3` | `pr, rr, yr` | Pitch, roll and yaw rates, displayed in °/s |
| 80 | `f32` | `pressure` | Raw pressure channel |
| 84 | `f32` | `alt_diff` | Relative altitude, metres when enabled |

Watch the order when writing firmware. The angles start with **roll**, while the rates start with **pitch**. IRIS uses the quaternion for 3D orientation and displays the Euler fields as logged.

## Development

IRIS uses Rust 2024, Bevy 0.20.1 and bevy_egui 0.43.2. The decoder uses bytemuck, file selection uses rfd, OBJ loading uses tobj, and Serde handles the palette.

```sh
cargo check
cargo test
```

| Working on | Start here |
| --- | --- |
| Binary decoding and header validation | [telemetry.rs](src/telemetry.rs) |
| Timebase, interpolation and position integration | [playback.rs](src/playback.rs) |
| Offline zero-velocity corrections | [bench.rs](src/bench.rs) |
| Gyro and gravity checks | [diagnostics.rs](src/diagnostics.rs) |
| Cameras, route and attitude indicator | [main.rs](src/main.rs) · [route.rs](src/route.rs) · [axes.rs](src/axes.rs) |
| Aircraft geometry and scenery | [model.rs](src/model.rs) |
| Menus, timeline and palette | [ui.rs](src/ui.rs) · [colours.rs](src/colours.rs) |

<details>
<summary>Windows graphics or shutdown troubleshooting</summary>

Run each command separately from the project root in PowerShell. Close the viewer normally after each launch.

```powershell
.\diagnose.cmd dx12
.\diagnose.cmd vulkan
```

Compare the selected backend, last IRIS message and exit code in `iris-dx12.log` and `iris-vulkan.log`. Include those details, the GPU driver version and whether a log was open when reporting a crash.

</details>

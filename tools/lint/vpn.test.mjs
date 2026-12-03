// "Is a VPN on?" after YouTube refused a download: the phone asks Android, with a permission Android gives without a
// question, the PC asks Windows (app/src-tauri/src/vpn.rs has its tests). No name of a VPN and no address is asked for.
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");
const PLUGIN = "app/src-tauri/plugins/soundhood-ytdl";
const KOTLIN = `${PLUGIN}/android/src/main/java/com/mgmat/soundhood/ytdl`;

describe("the phone's answer", () => {
  const vpn = read(`${KOTLIN}/Vpn.kt`);

  it("has the permission it needs, declared by the plugin", () => {
    expect(read(`${PLUGIN}/android/src/main/AndroidManifest.xml`)).toContain('android:name="android.permission.ACCESS_NETWORK_STATE"');
  });

  it("is Android's word on the network the app uses, one of three", () => {
    expect(vpn).toContain("activeNetwork");
    expect(vpn).toContain("TRANSPORT_VPN");
    const said = [...new Set([...vpn.matchAll(/"(\w+)"/g)].map((m) => m[1]))].sort();
    expect(said).toEqual(["off", "on", "unknown"]);
  });

  it("reads no name and no address of the VPN", () => {
    expect(vpn).not.toMatch(/LinkProperties|interfaceName|NetworkInterface|allNetworks|linkAddresses|Log\./);
  });

  it("is asked by the Rust side only: the page has no command of the plugin for it", () => {
    expect(read(`${KOTLIN}/YtdlPlugin.kt`)).toContain("Vpn.state(");
    expect(read(`${PLUGIN}/src/mobile.rs`)).toContain('"vpnState"');
    expect(read(`${PLUGIN}/build.rs`)).not.toMatch(/vpn/i);
  });
});

describe("the PC's answer", () => {
  const vpn = read("app/src-tauri/src/vpn.rs");

  it("sends nothing and keeps nothing: no socket, no log, no event", () => {
    expect(vpn).not.toMatch(/UdpSocket|TcpStream|\bsend|println!|emit\(|log::|std::fs/);
  });

  it("leaves the host as one word", () => {
    expect(vpn).toMatch(/pub async fn vpn_state\(app: tauri::AppHandle\) -> Vpn/);
  });
});

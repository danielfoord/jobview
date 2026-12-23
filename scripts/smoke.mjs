// Starts a built app with a small project, and fails unless its window asks for the project and gets it.
//   node scripts/smoke.mjs <program> <screenshot.png>
import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const [program, shot] = process.argv.slice(2);
const dir = mkdtempSync(join(tmpdir(), "jobview-"));
const project = join(dir, "shed");
mkdirSync(join(project, "orders"), { recursive: true });
writeFileSync(join(project, "jobview.toml"), 'format = 1\nname = "Shed"\nroot = "shed"\nstages = ["Build"]\nlast_order = 1\n');
writeFileSync(join(project, "parts.toml"), '[[parts]]\nkey = "shed"\nname = "Shed"\nmade = true\ncategory = "Build"\n');
writeFileSync(join(project, "orders", "WO-001.toml"), 'name = "Build the shed"\nstage = "Build"\nmakes = "shed"\n\n[[steps]]\ntext = "Build it."\n');
const app = spawn(program, { env: { ...process.env, JOBVIEW_DATA: join(dir, "data"), JOBVIEW_PROJECT: project }, stdio: ["ignore", "inherit", "pipe"] });
let output = "";
let ended;
app.stderr.on("data", (d) => (output += d));
app.on("error", (e) => (ended = e.message));
app.on("exit", (code, signal) => (ended ??= `exit ${code ?? signal}`));

const loaded = () => output.includes("[jobview] sent the project");
for (let i = 0; i < 120 && !loaded() && !ended; i++) await sleep(500);
const ok = loaded();
if (ok) await sleep(5000); // to draw it

const powershell = `Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$b = New-Object System.Drawing.Bitmap $s.Width, $s.Height
[System.Drawing.Graphics]::FromImage($b).CopyFromScreen($s.Location, [System.Drawing.Point]::Empty, $s.Size)
$b.Save("${shot}")`;
const [tool, args] = {
  darwin: ["screencapture", ["-x", shot]],
  win32: ["powershell", ["-NoProfile", "-Command", powershell]],
  linux: ["import", ["-window", "root", shot]],
}[process.platform];
if (shot && spawnSync(tool, args, { stdio: "inherit" }).status !== 0) console.warn("no screenshot");

const crashed = ok && ended;
app.kill();
console.log(output.trim());
if (!ok || crashed) {
  console.error(`error: ${crashed ? "the app ended early" : "the window did not get the project"} (${ended ?? "still running"})`);
  process.exit(1);
}
console.log("ok: the app starts and shows the project");
process.exit(0);

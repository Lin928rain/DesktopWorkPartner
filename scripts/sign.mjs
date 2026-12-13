// Windows release key. Only the public half goes into the repository.
import {
  generateKeyPairSync,
  createPrivateKey,
  createPublicKey,
  sign,
  createHash,
} from "node:crypto";
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, mkdirSync, existsSync } from "node:fs";
import { join } from "node:path";

const directory = join(process.env.LOCALAPPDATA, "WorkPartnerRelease");
const file = join(directory, "ed25519.dpapi");
const pub = "src-tauri/update.pub";
const rawKey = (key) =>
  Buffer.from(key.export({ format: "jwk" }).x, "base64url").toString("base64");

function dpapi(operation, data) {
  const command = [
    "$ErrorActionPreference = 'Stop'",
    "Add-Type -AssemblyName System.Security",
    "$data = [Convert]::FromBase64String([Console]::ReadLine())",
    "$out = [Security.Cryptography.ProtectedData]::" +
      operation +
      "($data,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser)",
    "[Console]::Write([Convert]::ToBase64String($out))",
  ].join("; ");
  return Buffer.from(
    execFileSync(
      "powershell.exe",
      ["-NoProfile", "-NonInteractive", "-Command", command],
      {
        windowsHide: true,
        input: data.toString("base64") + "\n",
        encoding: "utf8",
      },
    ),
    "base64",
  );
}

if (process.argv[2] === "--init") {
  if (existsSync(file) || existsSync(pub))
    throw Error("Signing key or public key already exists");
  mkdirSync(directory, { recursive: true });
  const pair = generateKeyPairSync("ed25519");
  writeFileSync(
    file,
    dpapi("Protect", pair.privateKey.export({ type: "pkcs8", format: "der" })),
    { flag: "wx" },
  );
  writeFileSync(pub, rawKey(pair.publicKey) + "\n", { flag: "wx" });
  console.log("Created the signing key for this Windows user and wrote " + pub);
} else {
  const key = createPrivateKey({
    key: dpapi("Unprotect", readFileSync(file)),
    type: "pkcs8",
    format: "der",
  });
  if (rawKey(createPublicKey(key)) !== readFileSync(pub, "utf8").trim())
    throw Error("Wrong release key");
  const version = JSON.parse(readFileSync("package.json", "utf8")).version;
  const name = "WorkPartner-" + version + "-win-x64";
  const archive = readFileSync("release/" + name + ".zip");
  const notes = readFileSync("releases/v" + version + ".md", "utf8").trim();
  const sha256 = createHash("sha256").update(archive).digest("hex");
  const payload = JSON.stringify({
    app: "app.desktopworkpartner.desktop",
    target: "windows-x86_64",
    version,
    notes,
    sha256,
    size: archive.length,
  });
  if (Buffer.byteLength(payload) > 24000)
    throw Error("Release notes are too long");
  const signature = sign(null, Buffer.from(payload), key).toString("base64");
  writeFileSync(
    "release/latest.json",
    JSON.stringify({ payload, signature }, null, 2) + "\n",
  );
  console.log("Signed " + name + ".zip  " + sha256);
}

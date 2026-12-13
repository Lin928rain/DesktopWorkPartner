# 发布 Windows 稳定版

首次安装使用 GitHub Release 中的便携包。之后的更新使用 [GitHub 的最新发布附件地址](https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases) 获取 `latest.json`。客户端用内置公钥验证清单，再按已验证的版本号拼接固定仓库的下载地址。只接受版本号更高的 Windows x64 稳定版。

## 维护者操作

1. 保持 `package.json`、`package-lock.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock` 和 `src-tauri/tauri.conf.json` 版本一致，准备 `releases/v版本号.md` 纯文本说明。使用 x64 MSVC 工具链。
2. 从托盘退出旧实例。在拥有发布密钥的 Windows 用户账户下运行下列命令，检查每一步是否成功。

```powershell
npm ci
npm test
npm run release:signed
npm run test:desktop
cargo test --manifest-path src-tauri/Cargo.toml --bin workpartner signed_portable_release -- --ignored
```

3. 确认工作树干净，源码和对应标签已推送。将便携包和签名清单作为同一 Release 的附件发布，不要单独替换某一个附件。下面的命令使用当前项目版本。

```powershell
$v = (Get-Content package.json -Raw | ConvertFrom-Json).version
gh release create "v$v" "release/WorkPartner-$v-win-x64.zip" release/latest.json --verify-tag --latest --title "WorkPartner v$v" --notes-file "releases/v$v.md"
```

4. 在隔离数据目录启动旧版副本，确认可以检查更新、下载并重启，再核对桌面版本和 `dwp.exe --version`。不发布用于测试的低版本。

## 密钥和信任关系

`scripts/sign.mjs` 通过 Windows DPAPI 的 CurrentUser 范围保护 Ed25519 私钥。密钥文件位于 `%LOCALAPPDATA%\WorkPartnerRelease\ed25519.dpapi`，不随程序或仓库分发。请保留对应 Windows 用户的恢复能力，单独复制加密文件不能保证能在另一台电脑上解密。不要覆盖或重新生成密钥。无法再用原密钥签名时，已安装的客户端将拒绝新清单，需要手动安装带新公钥的可信版本。

分支项目在独立的签名环境中使用自己的应用标识、仓库地址与密钥。只有初始化独立信任链时才使用 `node scripts/sign.mjs --init`。程序内更新签名与 Windows 可执行文件的 Authenticode 签名彼此独立。

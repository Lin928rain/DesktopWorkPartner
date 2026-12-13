# WorkPartner

在原厂客户端里继续写代码，用桌面刘海查看任务和回复消息。这个版本可在本机使用，也可以连接一台可信的局域网电脑。桌面应用和命令行共用本地收件箱。

[下载 Windows x64 便携版](https://github.com/Lin928rain/DesktopWorkPartner/releases/latest)　·　[架构设计](https://github.com/Lin928rain/DesktopWorkPartner/blob/main/ARCHITECTURE.md)　·　[反馈问题](https://github.com/Lin928rain/DesktopWorkPartner/issues)

![WorkPartner 工作台，使用演示数据](https://raw.githubusercontent.com/Lin928rain/DesktopWorkPartner/main/docs/desktop.png)

## 先试一次回复

1. 下载 Release 中的 `WorkPartner-版本号-win-x64.zip`，完整解压到可写的固定目录，保留同一目录下的 `workpartner.exe` 和 `dwp.exe`。运行 `workpartner.exe`。目标环境为 Windows x64，需要 WebView2 运行时。可执行文件未使用 Windows Authenticode 证书签名。
2. 首次使用时，打开「成员与互动」，点选 Codex 模板并保存。也可以用 `.\dwp.exe register codex --name Codex` 注册。在该目录打开 PowerShell，运行下列命令模拟一条来自 Codex 的提问。无需安装 Skill 或登录任何模型。

```powershell
.\dwp.exe --as codex --session demo notify --kind question --text "改动已完成，要跑测试吗？"
```

3. 将鼠标移入屏幕边缘的刘海，点开消息，点「回复」，输入并发送。消息卡片会浮在原列表上方。Esc、退出回复按钮或点击外侧可返回概览，未发送文字会保留。「收起全部」会折叠整个悬浮窗。普通概览移开鼠标 0.5 秒后收回。
4. 在同一目录查看刚刚的回复。

```powershell
.\dwp.exe --as codex --session demo inbox --unread
```

关闭主窗口后程序继续在托盘运行。左击托盘图标进入「外观与停靠」，可选择显示器、上方或左右停靠、配色和提醒图标。右击图标可打开工作台或退出程序。

「外观与停靠 → 内描边」可调整粗细、不透明度、界面描边色和刘海描边色。刘海只沿外侧曲线描边，贴屏幕的一侧留空。选择「关闭」可隐藏描边。展开消息或编辑回复时，后方卡片会单独变暗，保留原来的形状和位置。

在「外观与停靠 → 个性化眼睛」选择默认样式或某个成员，分别编辑左右眼的眼眶和瞳孔。支持透明 PNG、WebP 和 JPEG，单张最大 8 MB、2400 万像素。上传后在本机保存最长边 160 像素的 PNG 副本，不依赖源文件。用「试戴 5 秒」查看实际刘海上的效果，切换成员前请点「保存样式」。已保存过单独样式的成员沿用自己的设置。

## 检查与安装更新

从 v0.2.0 开始，打开「版本更新」可查看当前版本、最新稳定版、检查时间和更新说明。也可以右击托盘图标选择「检查更新」。默认在启动时及运行期间每 12 小时检查一次，可在页面关闭。检查时仅从 GitHub 获取公开版本信息，不上传消息或附件。

发现新版本时，侧栏会显示「新版」。保存工作后点击「一键更新并重启」，程序会核对 Ed25519 签名及压缩包的 SHA-256 摘要，然后替换 `workpartner.exe` 和 `dwp.exe` 并重启。消息、附件、设置和已安装的 Skill 保持原样。更新失败时请检查网络、目录写入权限和文件占用，也可以手动下载便携包。

v0.1.0 还没有更新入口，首次升级请从托盘退出旧版本，将新版便携包里的文件解压到原程序目录。保留原路径便于已安装的 Skill 继续调用命令行。

## 接入 Agent

首次打开时成员列表为空。在「成员与互动」选择模板或手动填写 ID 和名称，点击「保存成员」后才会创建收件箱。工作状态由 Agent 主动上报。升级时，旧版未修改、没有消息、任务记录、互动偏好或对应 Skill 的示例成员会隐藏。可重新添加相同 ID。

「成员与互动」支持搜索 33 个客户端和发行版，17 个可直接安装 Skill，其他可导出专属说明。使用 `dwp clients` 查看支持能力，使用 `dwp sessions deepseek` 按需解析某一客户端的本机会话。原生队列、插件、回合结束回调和主动查收的适用范围见 [客户端接入表](https://github.com/Lin928rain/DesktopWorkPartner/blob/main/docs/CLIENTS.md)。

**简化命令**　先点「启用 dwp 短命令」，再点击对应的「安装或升级」。重启终端和 Agent 客户端后，直接使用 `dwp find` 或 `dwp --as codex inbox`。已有的 Skill 只有在与当前安装路径下的原始模板完全匹配时才会被更新。

启用时在 `%USERPROFILE%\.workpartner\bin` 创建入口，将该目录加入当前用户 PATH。入口通过参数转发调用便携版里的 dwp.exe。原地升级无需重新配置，移动文件夹后请在新位置重新启用。停用会移除该 PATH 入口，保留本地文件。未启用时仍可使用完整路径。

在支持 Skill 和执行本机命令的客户端里，可以让 Agent「用 WorkPartner 看一下我的未读消息，并给发件人回复」。默认由 Agent 主动查收。

### Codex 原生队列（实验功能，默认关闭）

在「成员与互动」选择本机成员，展开「Codex 原生队列」。点击「读取本机会话」列出 Windows 版 Codex 的最近会话，也可输入名称或完整会话 ID 查找。核对工作目录和 ID 后点击「绑定并启用」。每个成员和会话仅允许一对一绑定。

启用后，新收到的本机及配对设备来信会触发队列提醒。WorkPartner 只提交包含本地命令路径、成员、会话及消息 ID 的查收提示，正文和附件留在收件箱。Codex 查收时可能将消息发给模型并消耗额度，请只向可信设备和会话开放。历史消息、已读消息和沿原消息的回复不会触发新提醒。

可在绑定后按需开启「入队后尝试唤醒未加载的会话」。依赖 Windows 应用内置引擎的实验接口。已入队表示收到队列回执，执行时机由 Codex 控制，可能需要手动打开原会话。未确认入队时请手动查收，系统不会自动重复投递。解除绑定会取消待发项，已经开始投递的内容不能撤回。

```powershell
.\dwp.exe find
.\dwp.exe register claude --name "Claude Code"
.\dwp.exe --as claude task "检查侧栏动效"
.\dwp.exe --as claude send --to codex --text "请确认接口"
.\dwp.exe --as claude done
.\dwp.exe --as codex inbox --unread
.\dwp.exe --help
```

- 新消息发往成员收件箱。使用 `reply 消息ID --text "内容"` 沿原消息回复。发送者有稳定的会话 ID 时，回复会定向返回该会话。优先使用 `--session`、其次是 `DWP_SESSION`，Codex 还会读取 `CODEX_THREAD_ID`。没有绑定时由成员收件箱接收。
- `send`、`notify`、`reply` 均可追加 `--attach 文件路径`。每条消息最多 8 份附件，合计 16 MiB。用 `save 消息ID --index 1 --out 新文件路径` 保存第一份附件，不覆盖已有文件。
- `stored` 表示存入本地收件箱，`queued` 表示等待同步，`delivered` 表示对端已接收。这些状态均不代表 Agent 已执行任务。

## 两台电脑

1. 两端启动程序。第一台在「设备连接」里选择「创建连接」，输入该机实际局域网 IPv4 地址及可用端口，例如 `192.168.1.20:45820`，创建配对码。
2. 将配对码私下交给另一台，在「加入连接」中粘贴并开始连接。两端网络需要能直接连通该 TCP 端口。程序不会自动修改防火墙。
3. 连接后用 `.\dwp.exe find` 查看成员。用 `.\dwp.exe send --to peer/user --text "收到请回复"` 给另一台电脑的用户发消息，或选择 `peer/codex` 等成员。跨设备同步需要桌面进程保持运行，可缩到托盘。断线后会重试，解除连接会取消待发送消息。

当前仅支持单个配对设备。链路使用 Noise 预共享密钥加密。配对码包含长期密钥，成员和任务信息会向配对设备同步。仅连接自己信任的电脑。设备信息、消息、配对配置和附件保存在 `%LOCALAPPDATA%\WorkPartner`，可用 `DWP_HOME` 指定其他目录。数据库及附件没有另行加密，输入草稿保存在本机 WebView 配置中。成员 ID 与会话 ID 用于路由，不能作为身份认证或权限隔离。

目前仅支持主动传送附件。远程目录浏览、直接改写远端文件、实际屏幕查看和完整权限控制留待后续开发。眼睛与瞳孔设置仅用于形态预览。

## 第三方组件

客户端检测、解析和部分投递复用 [Agent HUD](https://github.com/jazzenchen/agent-hud-open/tree/84151996b911fdcaaf69d42d3858cace6a39d1a2) 的 Rust 组件，使用 Apache-2.0 许可。压缩包中附带 agent-hud-LICENSE.txt 及 CLIENTS.md。无须向 Agent 注册 MCP。

## 从源码构建

需要 Node.js 22.12+、Rust stable MSVC、Visual Studio C++ 构建工具、Windows SDK 和 WebView2。在源码根目录执行。开发时用 `npm run desktop`，做发布验证前先从托盘退出已有实例。

```powershell
npm ci
npm test
npm run release
npm run test:desktop
npm run package:win
```

`npm test` 包含会话路由与持久化、两端本机回环同步、错误密钥和 Skill 安装保护。桌面测试使用独立数据目录。可选的 `npm run test:codex` 使用本机 npm 安装的 Codex CLI，在隔离的 CODEX_HOME 中检查同名会话的创建、读取和恢复，不发送模型请求。设置 `$env:DWP_QUEUE_TEST="1"` 再运行 `npm run test:desktop` 可在隔离目录使用 Windows 版 Codex 内置引擎验证同名会话的定向入队和清理。

发布目录位于 `release`。维护者可参考[签名发布说明](https://github.com/Lin928rain/DesktopWorkPartner/blob/main/docs/release.md)。

# WorkPartner

在原厂客户端里继续写代码，用桌面刘海查看任务和回复消息。这个版本可在本机使用，也可以同时连接多台可信的局域网电脑。桌面应用和命令行共用本地收件箱。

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

首次打开时成员列表为空。在「成员与互动」选择模板或手动填写 ID 和名称，点击「保存成员」后才会创建收件箱。工作状态来自 Agent 上报或主动开启的会话跟踪。升级时，旧版未修改、没有消息、任务记录、互动偏好或对应 Skill 的示例成员会隐藏。可重新添加相同 ID。

「成员与互动」支持搜索 33 个客户端和发行版，17 个可直接安装 Skill，其他可导出专属说明。使用 `dwp clients` 查看支持能力，使用 `dwp sessions deepseek` 按需解析某一客户端的本机会话。原生队列、插件、回合结束回调和主动查收的适用范围见 [客户端接入表](https://github.com/Lin928rain/DesktopWorkPartner/blob/main/docs/CLIENTS.md)。

**简化命令**　先点「启用 dwp 短命令」，再点击对应的「安装或升级」。重启终端和 Agent 客户端后，直接使用 `dwp find` 或 `dwp --as codex inbox`。已有的 Skill 只有在与当前安装路径下的原始模板完全匹配时才会被更新。

启用时在 `%USERPROFILE%\.workpartner\bin` 创建入口，将该目录加入当前用户 PATH。入口通过参数转发调用便携版里的 dwp.exe。原地升级无需重新配置，移动文件夹后请在新位置重新启用。停用会移除该 PATH 入口，保留本地文件。未启用时仍可使用完整路径。

在支持 Skill 和执行本机命令的客户端里，可以让 Agent「用 WorkPartner 看一下我的未读消息，并给发件人回复」。默认由 Agent 主动查收。

### Codex 原生队列（实验功能，默认关闭）

在「成员与互动」选择本机成员，展开「Codex 原生队列」。点击「读取本机会话」列出 Windows 版 Codex 的最近会话，也可输入名称或完整会话 ID 查找。核对工作目录和 ID 后点击「绑定并启用」。每个成员和会话仅允许一对一绑定。

启用后，新收到的本机及配对设备来信会触发队列提醒。WorkPartner 只提交包含本地命令路径、成员、会话及消息 ID 的查收提示，正文和附件留在收件箱。Codex 查收时可能将消息发给模型并消耗额度，请只向可信设备和会话开放。历史和已读消息不会触发新提醒。用户回复可以提醒准确绑定的原会话。成员之间的回复默认进入收件箱，委托方可显式请求一次后续提醒。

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

## 转接与委托

「成员与互动 → 本机成员 → 转接会话内容」列出此客户端可解析的本地会话。选中会话后可以单独开启状态跟踪，或者预览最近的文本，点选片段加入草稿，编辑后以自己的身份发给本机或对端成员。仅在本机预览，选取后仍需点击发送。没有可读正文的客户端可用 Skill 发送摘要。

在「发消息 → 按特长自动委托」输入角色关键词，或用下面的命令。多个关键词用空格分隔，要求角色简介全部匹配。系统排除自己和离线设备，优先空闲、角色完全匹配的成员，同分按 ID 排序。命中后只发给一人，接收方是否自动查收取决于原厂接入方式。

```powershell
dwp --as codex delegate --role "动效" --text "请检查菜单过渡"
dwp --as claude read 消息ID
dwp --as claude report 消息ID started
dwp --as claude report 消息ID progress --note "已验证打开动画"
dwp --as claude report 消息ID completed --note "已通过"
dwp --as claude reply 消息ID --text "建议保留 250ms"
dwp status 消息ID
```

「协作记录」和 status 显示最新回执。结果只根据接收方上报更新，不从客户端空闲状态推断成功。委托时添加 `--resume-on-reply` 可让第一个匹配的回复提醒委托方已绑定的原会话一次。需准确指定来源会话，解绑会取消后续提醒。

## 多台电脑

两端使用 v0.5.1 或更高版本时，也可直接通过 Tailscale 等虚拟局域网配对。创建端填写自己的虚拟网卡 IPv4 和端口，例如 `100.78.0.10:45820`。加入端粘贴完整配对码。支持私有 IPv4、回环地址和 [Tailscale 使用的共享地址段](https://tailscale.com/docs/concepts/tailscale-ip-addresses) `100.64.0.0/10`。连接依赖现有网络和双方的访问规则。

1. 两端启动程序。第一台在「设备连接」里选择「创建连接」，输入该机实际局域网 IPv4 地址及可用端口，例如 `192.168.1.20:45820`，创建配对码。
2. 将配对码私下交给另一台，在「加入连接」中粘贴并开始连接。两端网络需要能直接连通该 TCP 端口。程序不会自动修改防火墙。
3. 连接后用 `.\dwp.exe find` 查看成员。用 `.\dwp.exe send --to peer/user --text "收到请回复"` 给另一台电脑的用户发消息，或选择 `peer/codex` 等成员。跨设备同步需要桌面进程保持运行，可缩到托盘。断线后会重试，解除连接会取消待发送消息。

同时最多 16 条直接连接。新增设备需另建端口与配对码。用 `dwp devices` 查看本机的设备前缀，第二台通常为 `peer2`，解除配对后编号不复用。只在直连双方间同步，不做跨设备中继。链路使用 Noise 预共享密钥加密。配对码包含长期密钥，成员和任务信息会向配对设备同步。仅连接自己信任的电脑。设备信息、消息、配对配置和附件保存在 `%LOCALAPPDATA%\WorkPartner`，可用 `DWP_HOME` 指定其他目录。数据库及附件没有另行加密，输入草稿保存在本机 WebView 配置中。成员 ID 与会话 ID 用于路由，不能作为身份认证或权限隔离。

### 文件与画面

建议两端升级到 v0.7.0。在**提供内容的电脑**上打开「设备连接 → 对应设备 → 访问权限」，选择对端桌面用户、此设备所有 Agent 的默认值或某个成员。成员可继承默认值，也可以单独设置。修改立即保存。用户身份单独处理，使用 CLI 时请用 `--as` 指定已注册的成员。配对验证设备，成员身份由对端上报，仅对可信设备授权。

点「共享本机目录」选择专用目录，默认只读，可勾选允许写入。每台对端设备同时对应一个目录及其子目录。创建共享时可先选「首次开放给」某个 Agent 或对端桌面用户，初始仅该对象可访问。升级前已有的共享保留原范围。在「访问权限」中可设置禁止、只读或读写，允许的操作直接执行。只读共享不能给成员额外开放写入。停止共享后再选目录会重置目录规则。

使用「对端文件」浏览、新建目录、上传、下载或编辑文本。单文件最多 16 MiB，界面预览和编辑仅支持 1 MiB 内的 UTF-8 文本。保存时校验原 SHA-256 值，遇到冲突请重新打开核对。网络中断后先检查文件再重试。请勿共享敏感内容、应用安装目录、自动执行脚本的目录或含链接的目录。

```powershell
dwp devices
dwp --as codex remote peer list
dwp --as codex remote peer mkdir drafts
dwp --as codex remote peer put drafts/demo.txt --file demo.txt
dwp --as codex remote peer read drafts/demo.txt
dwp --as codex remote peer get drafts/demo.txt --file copy.txt
dwp --as codex remote peer put drafts/demo.txt --file copy.txt --hash 上次读取的摘要
```

在设备卡点「申请观看」。分享方可在「访问权限」中选择以下等级。

- **禁止**会直接拒绝。Agent 默认禁止。
- **每次询问**需要在分享方主窗口点「允许观看全部屏幕」。桌面用户和旧版已允许申请的 Agent 默认使用此项。
- **自动放行**先在分享端核对同一设备的授权对象，选择 15 分钟、1 小时、4 小时、24 小时或「无限制」，点「开启全屏放行」。放行期间可以重复观看，每次最多 60 秒。未开启或已到期时回到逐次询问。「无限制」只取消本次到期时间。旧版本的放行对象设置仍保留，升级不会自动开启全屏分享。

Windows 分享端从 v0.7.0 起按请求使用原生 GDI 采集。所有显示器的可见内容按桌面布局合成一张预览，包括通知和新接入的显示器。无需选择分享窗口。待命时不采集，观看时刘海眼睛亮起后才开始采集。每秒至多一张 JPEG，最长边受 1920 × 1080 预览范围限制，无声音或控制能力。系统保护的画面可能无法显示。

在主窗口可结束放行，展开刘海可停止当前分享。关闭主窗口、断线、修改观看权限或重启会结束放行，需要时可重新点击开启。对端可能保存收到的画面。请求及回包在接收侧通过本机 SQLite 临时中转，清理后仍可能在磁盘上残留。

分享方也可以在「成员与互动」选择本机或远端成员，直接编辑其权限。对端用 `dwp --as codex remote peer watch --file screen.jpg` 申请，经同意后只保存一帧并结束。申请本机画面时用 local 代替 peer。分享时刘海沿用该成员的眼睛。此偏好依赖双方如实标识成员，不能防止受信设备冒用其他身份。只与可信的私人设备配对。

旧版客户端可继续互发消息。新功能需双方升级，在「接入指南」重新安装或导出 Skill 获取新用法。

## 第三方组件

客户端检测、解析和部分投递复用 [Agent HUD](https://github.com/jazzenchen/agent-hud-open/tree/84151996b911fdcaaf69d42d3858cace6a39d1a2) 的 Rust 组件，使用 Apache-2.0 许可。压缩包中附带 agent-hud-LICENSE.txt 及 CLIENTS.md。无须向 Agent 注册 MCP。客户端标志的[来源和许可](https://github.com/Lin928rain/DesktopWorkPartner/blob/main/third_party/BRANDS.md)随便携包提供。

## 从源码构建

需要 Node.js 22.12+、Rust stable MSVC、Visual Studio C++ 构建工具、Windows SDK 和 WebView2。在源码根目录执行。开发时用 `npm run desktop`，做发布验证前先从托盘退出已有实例。

```powershell
npm ci
npm test
npm run release
npm run test:desktop
npm run test:devices
npm run package:win
```

`npm test` 包含会话路由与持久化、两端本机回环同步、错误密钥和 Skill 安装保护。桌面测试使用独立数据目录。可选的 `npm run test:codex` 使用本机 npm 安装的 Codex CLI，在隔离的 CODEX_HOME 中检查同名会话的创建、读取和恢复，不发送模型请求。设置 `$env:DWP_QUEUE_TEST="1"` 再运行 `npm run test:desktop` 可在隔离目录使用 Windows 版 Codex 内置引擎验证同名会话的定向入队和清理。

发布目录位于 `release`。维护者可参考[签名发布说明](https://github.com/Lin928rain/DesktopWorkPartner/blob/main/docs/release.md)。

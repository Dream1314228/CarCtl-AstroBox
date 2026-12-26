# CarCtl 手机桥（AstroBox v2 插件）

给 CarCtl 手环（com.dream.carctl）用的手机端插件：

- 在手机 AstroBox 里完成长安账号短信验证码登录（发码 / 登录 / 拉车辆列表）
- 保存 refreshToken、carId、PIN，握手时自动推给手环（CFG 消息）
- 同时实现 SimpleFetch 旧版协议（SF_HANDSHAKE / SF_PING / SF_REQUEST / SF_RESPONSE），手环的 HTTP 请求直接走本插件

协议部分与 FetchBridge 思路相同，按 AGPL-3.0 发布（见 LICENSE）。

# 提交前隐私检查

克隆后在仓库根目录执行以下命令，将用户名和邮箱替换成自己的 GitHub 用户名及 GitHub 邮箱设置中提供的匿名地址。

    git config --local user.name YOUR_LOGIN
    git config --local user.email ID+YOUR_LOGIN@users.noreply.github.com
    git config --local core.hooksPath .githooks
    python scripts/privacy.py index

需要 Python 3.9 或更高版本。提交前检查暂存快照、Git 作者和提交说明。GitHub Actions 复查推送快照与历史提交身份及说明。远端检查发生在推送后，不能防止第一次公开。

报告只显示对象编号和类别。用 git ls-files -s 查找对应文件，移除真实数据后重新暂存。仅允许已审核的上游署名、协议常量和测试样例。请勿提交真实账号、网卡地址、配置、抓包、截图或安装包。发行附件使用 Releases。

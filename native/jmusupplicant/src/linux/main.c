#include "../windows/jmu.h"
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static volatile sig_atomic_t stopped;

static void stop(int sig)
{
    (void)sig;
    stopped = 1;
}

static int event(void *context, int code)
{
    (void)context;
    static const char *messages[] = {"", "开始认证", "发送身份", "响应挑战", "已上线", "心跳"};
    if (code >= JMU_STARTED && code <= JMU_HEARTBEAT)
        fprintf(stderr, "%s\n", messages[code]);
    return stopped;
}

static int report(int code)
{
    static const char *errors[] = {"", "认证被拒绝", "认证超时", "连接中断",
        "找不到以太网接口", "无法收发数据，请检查 CAP_NET_RAW 权限和网线",
        "账号或密码无效，请检查 GBK 编码和长度", "系统错误"};
    if (code)
        fprintf(stderr, "%s\n", errors[code]);
    return code;
}

int main(int argc, char **argv)
{
    if (argc == 3 && !strcmp(argv[1], "--check")) {
        int result = jmu_check(argv[2]);
        if (!result)
            puts("网卡可打开");
        return report(result);
    }
    if (argc != 4 || strlen(argv[3]) != 1 || !strchr("0123", argv[3][0])) {
        fprintf(stderr, "用法: %s 网卡 账号 服务编号\n"
                "0 校园网 / 1 联通 / 2 移动 / 3 电信\n"
                "检查: %s --check 网卡\n", argv[0], argv[0]);
        return argc == 2 && !strcmp(argv[1], "--help") ? 0 : JMU_INVALID_INPUT;
    }
    int result = jmu_check(argv[1]);
    if (result)
        return report(result);
    char *password = getpass("密码: ");
    if (!password)
        return report(JMU_INVALID_INPUT);
    signal(SIGINT, stop);
    signal(SIGTERM, stop);
    result = jmu_authenticate(argv[1], (const uint8_t *)argv[2], strlen(argv[2]),
                              (const uint8_t *)password, strlen(password),
                              argv[3][0] - '0', event, NULL);
    explicit_bzero(password, strlen(password));
    return report(result);
}

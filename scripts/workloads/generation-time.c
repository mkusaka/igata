// Keep the launcher small so the translator's wait4 peak does not
// inherit the Python reporting process's resident set on Linux.
#define _DEFAULT_SOURCE
#include <errno.h>
#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    struct timespec start, finish;
    if (clock_gettime(CLOCK_MONOTONIC, &start) != 0) return 2;
    pid_t pid = fork();
    if (pid < 0) return 2;
    if (pid == 0) {
        if (dup2(STDERR_FILENO, STDOUT_FILENO) < 0) _exit(126);
        execvp(argv[1], argv + 1);
        perror("execvp");
        _exit(127);
    }
    int status;
    struct rusage usage;
    while (wait4(pid, &status, 0, &usage) < 0) {
        if (errno != EINTR) return 2;
    }
    if (clock_gettime(CLOCK_MONOTONIC, &finish) != 0) return 2;
    if (WIFSIGNALED(status)) return 128 + WTERMSIG(status);
    if (!WIFEXITED(status)) return 2;
    if (WEXITSTATUS(status) != 0) return WEXITSTATUS(status);
    long long elapsed_ns = (finish.tv_sec - start.tv_sec) * 1000000000LL
                         + finish.tv_nsec - start.tv_nsec;
    printf("%lld %ld\n", elapsed_ns, usage.ru_maxrss);
    return 0;
}

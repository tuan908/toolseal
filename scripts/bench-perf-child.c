/* Measure one invocation in a small process, not in the Python fixture generator. */
#define _GNU_SOURCE
#include <fcntl.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void fail(const char *message) {
    perror(message);
    exit(125);
}

int main(int argc, char **argv) {
    if (argc < 4) return 125;
    struct timespec start, end;
    if (clock_gettime(CLOCK_MONOTONIC, &start) < 0) fail("clock_gettime");
    pid_t child = fork();
    if (child < 0) fail("fork");
    if (child == 0) {
        int out = open(argv[1], O_WRONLY | O_CREAT | O_TRUNC, 0600);
        int err = open(argv[2], O_WRONLY | O_CREAT | O_TRUNC, 0600);
        if (out < 0 || err < 0 || dup2(out, 1) < 0 || dup2(err, 2) < 0) _exit(125);
        close(out);
        close(err);
        execv(argv[3], argv + 3);
        _exit(126);
    }
    struct rusage usage;
    int status;
    while (wait4(child, &status, 0, &usage) < 0) {
        if (errno != EINTR) fail("wait4");
    }
    if (clock_gettime(CLOCK_MONOTONIC, &end) < 0) fail("clock_gettime");
    double wall = 1000.0 * (end.tv_sec - start.tv_sec) + 1e-6 * (end.tv_nsec - start.tv_nsec);
    double cpu = 1000.0 * (usage.ru_utime.tv_sec + usage.ru_stime.tv_sec) +
        0.001 * (usage.ru_utime.tv_usec + usage.ru_stime.tv_usec);
    printf("%.6f %ld %.6f\n", wall, usage.ru_maxrss, cpu);
    return WIFEXITED(status) ? WEXITSTATUS(status) : 125;
}

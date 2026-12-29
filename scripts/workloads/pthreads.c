// WASI SDK pthreads. Each worker publishes its initialized thread-local slot,
// participates in a condition-variable rendezvous, and returns a checksum.
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>

enum { WORKERS = 4, ITERATIONS = 2048 };
static pthread_mutex_t mu = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t gate = PTHREAD_COND_INITIALIZER;
static _Thread_local uint32_t tls = 11;
static _Atomic uint32_t increments;
static uint32_t ready, released, sum;

static void *worker(void *payload) {
    uintptr_t id = (uintptr_t)payload;
    tls += id;
    pthread_mutex_lock(&mu);
    ready++;
    pthread_cond_broadcast(&gate);
    while (!released) pthread_cond_wait(&gate, &mu);
    pthread_mutex_unlock(&mu);
    for (unsigned i = 0; i < ITERATIONS; ++i) {
        atomic_fetch_add(&increments, 1);
        pthread_mutex_lock(&mu);
        sum += tls;
        pthread_mutex_unlock(&mu);
    }
    return (void *)(uintptr_t)tls;
}

int main(void) {
    pthread_t threads[WORKERS];
    for (unsigned i = 0; i < WORKERS; ++i)
        if (pthread_create(&threads[i], NULL, worker, (void *)(uintptr_t)(i + 1))) return 10 + i;
    pthread_mutex_lock(&mu);
    while (ready != WORKERS) pthread_cond_wait(&gate, &mu);
    released = 1;
    pthread_cond_broadcast(&gate);
    pthread_mutex_unlock(&mu);
    for (unsigned i = 0; i < WORKERS; ++i) {
        void *result;
        if (pthread_join(threads[i], &result)) return 20 + i;
        if ((uintptr_t)result != 12 + i) return 30 + i;
    }
    if (tls != 11 || sum != (12 + 13 + 14 + 15) * ITERATIONS) return 40;
    if (atomic_load(&increments) != WORKERS * ITERATIONS) return 41;
    puts("pthreads: 4 agents, 8192 atomic increments, 110592 protected sum");
    return 0;
}

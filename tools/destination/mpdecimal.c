// Single-threaded libmpdec half of the destination benchmark.
#include <assert.h>
#include <mpdecimal.h>
#include <stdint.h>

#define N 256
static mpd_t *a[N], *b[N], *left[N], *dst;
static mpd_context_t ctx;
static uint32_t flags;
static size_t calls;
#ifdef COUNT
static void *(*allocate)(size_t);
static void *(*zeroed)(size_t, size_t);
static void *(*resize)(void *, size_t);
static void *count_alloc(size_t n) { calls++; return allocate(n); }
static void *count_zeroed(size_t n, size_t w) { calls++; return zeroed(n, w); }
static void *count_resize(void *p, size_t n) { calls++; return resize(p, n); }
#endif

void prepare(void) {
#ifdef COUNT
    allocate = mpd_mallocfunc;
    zeroed = mpd_callocfunc;
    resize = mpd_reallocfunc;
    mpd_mallocfunc = count_alloc;
    mpd_callocfunc = count_zeroed;
    mpd_reallocfunc = count_resize;
#endif
    mpd_defaultcontext(&ctx);
    ctx.round = MPD_ROUND_HALF_EVEN;
    dst = mpd_qnew();
    assert(dst);
    for (int i = 0; i < N; i++) {
        a[i] = mpd_qnew();
        b[i] = mpd_qnew();
        left[i] = mpd_qnew();
        assert(a[i] && b[i] && left[i]);
    }
}
void inputs(int i, const char *x, const char *y) {
    flags = 0;
    mpd_qset_string_exact(a[i], x, &flags);
    mpd_qset_string_exact(b[i], y, &flags);
    assert(flags == 0);
}
void reset_left(void) {
    for (int i = 0; i < N; i++) {
        int ok = mpd_qcopy(left[i], a[i], &flags);
        assert(ok);
    }
}
void precision(int p) {
    ctx.prec = p;
    flags = 0;
}
static void apply(int op, mpd_t *r, const mpd_t *x, const mpd_t *y) {
    switch (op) {
    case 0: mpd_qadd(r, x, y, &ctx, &flags); break;
    case 1: mpd_qsub(r, x, y, &ctx, &flags); break;
    case 2: mpd_qmul(r, x, y, &ctx, &flags); break;
    case 3: mpd_qdiv(r, x, y, &ctx, &flags); break;
    case 4: mpd_qrem(r, x, y, &ctx, &flags); break;
    case 5: mpd_qfma(r, x, y, y, &ctx, &flags); break;
    case 6: mpd_qplus(r, x, &ctx, &flags); break;
    default: assert(0);
    }
}
char *reference(int op, int alias, int i) {
    mpd_t *r = alias ? left[i] : dst;
    apply(op, r, alias ? r : a[i], b[i]);
    return mpd_to_sci(r, 1);
}
void release_string(char *s) { mpd_free(s); }
size_t run_mpd(int op, int alias) {
    calls = 0;
    for (int i = 0; i < N; i++) {
        if (alias) apply(op, left[i], left[i], b[i]);
        else apply(op, dst, a[i], b[i]);
    }
    return calls;
}
void finish(void) {
    for (int i = 0; i < N; i++) {
        mpd_del(a[i]);
        mpd_del(b[i]);
        mpd_del(left[i]);
    }
    mpd_del(dst);
}

/* Heavy-workload driver for hyperfine: `bench <workload> <iterations>`.
 * Links against either the Rust library or upstream arthoolbox-c. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "atb/ratio.h"
#include "atb/span.h"
#include "atb/span/ints.h"
#include "atb/span/string.h"
#include "atb/string.h"
#include "atb/time.h"

#define MiB (1024u * 1024u)

static volatile uint64_t sink;

static struct atb_StrView view(char const *data, size_t size) {
  struct atb_StrView v = {data, size};
  return v;
}

/* Integer -> string in all 4 bases, signed and unsigned. */
static void fromint(long n) {
  static ATB_INT_BASE const bases[] = {K_ATB_INT_BIN, K_ATB_INT_OCT,
                                       K_ATB_INT_DEC, K_ATB_INT_HEX};
  char buf[80];
  struct atb_StrSpan rem;
  struct atb_Error err;
  for (long i = 0; i < n; ++i) {
    uint64_t v = (uint64_t)i * 0x9E3779B97F4A7C15u;
    for (int b = 0; b < 4; ++b) {
      struct atb_StrSpan dest = {buf, sizeof(buf)};
      sink += atb_String_FromInt_u(v, bases[b], dest, &rem, &err);
      sink += atb_String_FromInt_i((intmax_t)v, bases[b], dest, &rem, &err);
      sink += rem.size;
    }
  }
}

/* Base prefix detection over a mix of inputs. */
static void getintbase(long n) {
  static char const *const inputs[] = {"0x1F", "0b101", "0o17", "017",
                                       "-123", "42", "0", "zz"};
  ATB_INT_BASE base;
  struct atb_StrView rem;
  struct atb_Error err;
  for (long i = 0; i < n; ++i) {
    char const *s = inputs[i & 7];
    sink += atb_String_GetIntBase(view(s, strlen(s)), &base, &rem, &err);
    sink += base;
  }
}

/* Substring / char-set searches in a 1 MiB haystack, match at the far end. */
static void search(long n, int kind) {
  size_t const size = 1 * MiB;
  char *hay = malloc(size);
  memset(hay, 'a', size);
  memcpy(kind == 1 ? hay : hay + size - 4, kind == 1 ? "baaa" : "aaab", 4);
  if (kind == 2) hay[size - 1] = 'z';
  size_t where = 0;
  for (long i = 0; i < n; ++i) {
    switch (kind) {
      case 0: sink += atb_StrView_Find(view(hay, size), view("aaab", 4), &where); break;
      case 1: sink += atb_StrView_RFind(view(hay, size), view("baaa", 4), &where); break;
      default: sink += atb_StrView_Find_FirstOf(view(hay, size), view("xyz", 3), &where);
    }
    sink += where;
  }
  free(hay);
}

/* 16 MiB buffers: fill, copy, three-way compare. */
static void memops(long n, int kind) {
  size_t const count = 4 * MiB; /* u32 elements */
  uint32_t *a = malloc(count * 4), *b = malloc(count * 4);
  memset(a, 1, count * 4);
  memset(b, 1, count * 4);
  b[count - 1] = 2;
  struct atb_Span_u32 sa = atb_Span_u32_From(a, count);
  struct atb_Span_u32 sb = atb_Span_u32_From(b, count);
  struct atb_Span_u32 rem;
  atb_View_Copy_Opt_t opt = {0, 0};
  for (long i = 0; i < n; ++i) {
    uint32_t v = (uint32_t)i;
    switch (kind) {
      case 0: atb_Span_u32_Fill(sa, &v); sink += a[count - 1]; break;
      case 1:
        sink += atb_View_u32_Copy(atb_View_u32_From_Span(sb), sa, opt, &rem);
        sink += a[i % count];
        break;
      default:
        sink += (uint64_t)atb_View_u32_Compare(atb_View_u32_From_Span(sa),
                                               atb_View_u32_From_Span(sb));
    }
  }
  free(a);
  free(b);
}

/* Ratio arithmetic: apply, reduce, compare. */
static void ratio(long n) {
  for (long i = 1; i <= n; ++i) {
    struct atb_Ratio r = {(uint32_t)(i * 7 + 3), (uint32_t)(i * 3 + 1)};
    struct atb_Ratio s = {(uint32_t)(i * 5 + 2), (uint32_t)(i * 2 + 1)};
    uint64_t out64 = 0;
    struct atb_Ratio red;
    int cmp = 0;
    sink += atb_Ratio_Apply_u64(r, (uint64_t)i * 1000003u, &out64) + out64;
    sink += atb_Ratio_Reduce(r, &red) + red.num;
    sink += atb_Ratio_Compare(r, s, &cmp) + (uint64_t)cmp;
  }
}

/* Timestamp conversion to timespec. */
static void timespec_set(long n) {
  static struct atb_Ratio const units[] = {{1, 1000}, {1, 1000000}, {1, 1000000000}, {1, 1}};
  struct timespec ts;
  for (long i = 0; i < n; ++i) {
    sink += atb_timespec_Set(&ts, (uint64_t)i * 123457u, units[i & 3]);
    sink += (uint64_t)ts.tv_nsec;
  }
}

int main(int argc, char **argv) {
  if (argc != 3) {
    fprintf(stderr, "usage: %s <workload> <iterations>\n", argv[0]);
    return 2;
  }
  char const *w = argv[1];
  long n = atol(argv[2]);
  if (!strcmp(w, "fromint")) fromint(n);
  else if (!strcmp(w, "getintbase")) getintbase(n);
  else if (!strcmp(w, "find")) search(n, 0);
  else if (!strcmp(w, "rfind")) search(n, 1);
  else if (!strcmp(w, "firstof")) search(n, 2);
  else if (!strcmp(w, "fill")) memops(n, 0);
  else if (!strcmp(w, "copy")) memops(n, 1);
  else if (!strcmp(w, "compare")) memops(n, 2);
  else if (!strcmp(w, "ratio")) ratio(n);
  else if (!strcmp(w, "timespec")) timespec_set(n);
  else {
    fprintf(stderr, "unknown workload %s\n", w);
    return 2;
  }
  printf("%llu\n", (unsigned long long)sink);
  return 0;
}

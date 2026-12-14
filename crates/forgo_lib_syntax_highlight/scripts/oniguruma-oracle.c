/*
 * The real Oniguruma, as VS Code runs it (vscode-oniguruma: UTF-8,
 * ONIG_SYNTAX_DEFAULT, ONIG_OPTION_CAPTURE_GROUP), for src/regex/tests.rs
 * to compare the regex engine with. Built by scripts/build-oniguruma.sh.
 *
 * Reads commands on stdin, each a line and then that many bytes:
 *   P <len>\n<pattern>        compile; replies "ok <groups>" or "err <code>"
 *   S <start> <len>\n<text>   search with the last pattern from <start>;
 *                             replies "none", "error <code>", or
 *                             "match <start> <end>" per group (-1 unset)
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "oniguruma.h"

static unsigned char* read_bytes(long n) {
  unsigned char* buf = malloc(n + 1);
  if (n > 0 && fread(buf, 1, n, stdin) != (size_t)n) exit(2);
  buf[n] = 0;
  return buf;
}

int main(void) {
  OnigEncoding encs[1] = { ONIG_ENCODING_UTF8 };
  onig_initialize(encs, 1);
  regex_t* reg = NULL;
  OnigRegion* region = onig_region_new();
  char cmd;
  while (scanf(" %c", &cmd) == 1) {
    if (cmd == 'P') {
      long len;
      if (scanf(" %ld", &len) != 1 || getchar() != '\n') return 2;
      unsigned char* pat = read_bytes(len);
      if (reg) { onig_free(reg); reg = NULL; }
      OnigErrorInfo einfo;
      int r = onig_new(&reg, pat, pat + len, ONIG_OPTION_CAPTURE_GROUP,
                       ONIG_ENCODING_UTF8, ONIG_SYNTAX_DEFAULT, &einfo);
      if (r != ONIG_NORMAL) { reg = NULL; printf("err %d\n", r); }
      else printf("ok %d\n", onig_number_of_captures(reg));
      free(pat);
    } else if (cmd == 'S') {
      long start, len;
      if (scanf(" %ld %ld", &start, &len) != 2 || getchar() != '\n') return 2;
      unsigned char* text = read_bytes(len);
      if (!reg) { printf("error -1\n"); free(text); fflush(stdout); continue; }
      int r = onig_search(reg, text, text + len, text + start, text + len,
                          region, ONIG_OPTION_NONE);
      if (r == ONIG_MISMATCH) printf("none\n");
      else if (r < 0) printf("error %d\n", r);
      else {
        printf("match");
        for (int i = 0; i < region->num_regs; i++)
          printf(" %d %d", region->beg[i], region->end[i]);
        printf("\n");
      }
      free(text);
    } else return 2;
    fflush(stdout);
  }
  return 0;
}

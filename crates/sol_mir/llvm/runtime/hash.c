/* The seed of the hashes of `Map` and `Set` for a built program: the number of
   the text of `SOL_HASH_SEED`, or one drawn when it is first asked for. */
#define _DEFAULT_SOURCE
#include <stdatomic.h>
#include <stdint.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

/* FNV-1a, so that any text is a seed. */
static uint64_t number_of(const char *text) {
  uint64_t state = 0xcbf29ce484222325u;
  for (; *text != 0; text++) {
    state = (state ^ (unsigned char)*text) * 0x100000001b3u;
  }
  return state;
}

static uint64_t drawn(void) {
  uint64_t seed;
  if (getentropy(&seed, sizeof seed) != 0) {
    /* no source of random numbers: the clock and where the stack is */
    seed = (uint64_t)time(NULL) ^ (uint64_t)(uintptr_t)&seed;
  }
  return seed;
}

uint64_t solHashSeed(void) {
  static atomic_uint_fast64_t kept;
  static atomic_int is_kept;
  if (!atomic_load(&is_kept)) {
    const char *text = getenv("SOL_HASH_SEED");
    uint_fast64_t made = text != NULL ? number_of(text) : drawn();
    uint_fast64_t none = 0;
    /* of two threads that ask first, one decides */
    atomic_compare_exchange_strong(&kept, &none, made);
    atomic_store(&is_kept, 1);
  }
  return atomic_load(&kept);
}

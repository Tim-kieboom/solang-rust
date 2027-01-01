/* The environment variables of `std.env` for a built program. `vars` is the
   number of the environment: 0 is that of the operating system, the only one
   such a program can have, as the others are those of a test. A name is not
   ended by a 0. */
#include <stddef.h>
#include <stdlib.h>
#include <string.h>

static const char *variable(size_t vars, const unsigned char *name,
                            size_t length) {
  if (vars != 0) {
    abort();
  }
  if (memchr(name, '=', length) != NULL || memchr(name, 0, length) != NULL) {
    return NULL;
  }
  char *ended = malloc(length + 1);
  if (ended == NULL) {
    abort();
  }
  memcpy(ended, name, length);
  ended[length] = 0;
  const char *value = getenv(ended);
  free(ended);
  return value;
}

/* 0 for no such variable, otherwise the number of the bytes of its value and
 * 1. */
size_t solEnvLength(size_t vars, const unsigned char *name, size_t length) {
  const char *value = variable(vars, name, length);
  return value == NULL ? 0 : strlen(value) + 1;
}

size_t solEnvRead(size_t vars, const unsigned char *name, size_t length,
                  unsigned char *into, size_t capacity) {
  const char *value = variable(vars, name, length);
  if (value == NULL) {
    return 0;
  }
  size_t size = strlen(value);
  size_t read = size < capacity ? size : capacity;
  memcpy(into, value, read);
  return read;
}

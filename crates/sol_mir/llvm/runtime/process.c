/* The programs that `std.process` starts for a built program. `processes` is the
   number of the backend: 0 is that of the operating system, the only one such a
   program can have. */
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <spawn.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;

/* The outcome, the status and the two lengths, each 8 bytes. */
#define HEADER 32

enum { RAN, NOT_FOUND, PERMISSION_DENIED, FAILED };

typedef struct {
  unsigned char *bytes;
  size_t length;
  size_t capacity;
} Buffer;

static void *checked(void *memory) {
  if (memory == NULL) {
    abort();
  }
  return memory;
}

/* Reads what is there into `buffer`; 0 once the other end is closed. */
static int drain(int from, Buffer *buffer) {
  if (buffer->length == buffer->capacity) {
    buffer->capacity = buffer->capacity * 2 + 4096;
    buffer->bytes = checked(realloc(buffer->bytes, buffer->capacity));
  }
  ssize_t count = read(from, buffer->bytes + buffer->length,
                       buffer->capacity - buffer->length);
  if (count < 0) {
    return errno == EINTR;
  }
  buffer->length += (size_t)count;
  return count > 0;
}

/* Reads both pipes together, as a program that fills one of them waits. */
static void collect(int output, int errors, Buffer buffers[2]) {
  struct pollfd ends[2] = {{output, POLLIN, 0}, {errors, POLLIN, 0}};
  int open = 2;
  while (open > 0) {
    if (poll(ends, 2, -1) < 0) {
      if (errno == EINTR) {
        continue;
      }
      abort();
    }
    for (int index = 0; index < 2; index++) {
      if (ends[index].revents != 0 &&
          !drain(ends[index].fd, &buffers[index])) {
        ends[index].fd = -1;
        open--;
      }
    }
  }
}

/* The program and its arguments, as `exec` takes them. */
static char **arguments(char *words, size_t length) {
  size_t count = 0;
  for (size_t at = 0; at < length; at++) {
    count += words[at] == 0;
  }
  char **list = checked(malloc((count + 1) * sizeof *list));
  char *word = words;
  for (size_t index = 0; index < count; index++) {
    list[index] = word;
    word += strlen(word) + 1;
  }
  list[count] = NULL;
  return list;
}

static int spawned(char **list, pid_t *child, int output, int errors) {
  posix_spawn_file_actions_t actions;
  if (posix_spawn_file_actions_init(&actions) != 0) {
    abort();
  }
  posix_spawn_file_actions_addopen(&actions, 0, "/dev/null", O_RDONLY, 0);
  posix_spawn_file_actions_adddup2(&actions, output, 1);
  posix_spawn_file_actions_adddup2(&actions, errors, 2);
  int error = posix_spawnp(child, list[0], &actions, NULL, list, environ);
  posix_spawn_file_actions_destroy(&actions);
  return error;
}

static void put(unsigned char *at, uint64_t number) {
  for (int index = 0; index < 8; index++) {
    at[index] = (unsigned char)(number >> (8 * index));
  }
}

static unsigned char *block(int outcome, int status, const Buffer buffers[2]) {
  size_t output = buffers[0].length, errors = buffers[1].length;
  unsigned char *made = checked(malloc(HEADER + output + errors));
  put(made, (uint64_t)outcome);
  put(made + 8, (uint64_t)status);
  put(made + 16, output);
  put(made + 24, errors);
  if (output > 0) {
    memcpy(made + HEADER, buffers[0].bytes, output);
  }
  if (errors > 0) {
    memcpy(made + HEADER + output, buffers[1].bytes, errors);
  }
  return made;
}

static int outcome_of(int error) {
  if (error == ENOENT) {
    return NOT_FOUND;
  }
  return error == EACCES || error == EPERM ? PERMISSION_DENIED : FAILED;
}

/* A pipe whose ends are not left open in the programs that are started. */
static int pipe_ends(int ends[2]) {
  if (pipe(ends) != 0) {
    return 0;
  }
  fcntl(ends[0], F_SETFD, FD_CLOEXEC);
  fcntl(ends[1], F_SETFD, FD_CLOEXEC);
  return 1;
}

unsigned char *solProcessRun(size_t processes, const unsigned char *words,
                             size_t length) {
  if (processes != 0 || length == 0) {
    abort();
  }
  Buffer buffers[2] = {{NULL, 0, 0}, {NULL, 0, 0}};
  int output[2], errors[2];
  if (!pipe_ends(output)) {
    return block(FAILED, 0, buffers);
  }
  if (!pipe_ends(errors)) {
    close(output[0]);
    close(output[1]);
    return block(FAILED, 0, buffers);
  }
  char *copy = checked(malloc(length));
  memcpy(copy, words, length);
  char **list = arguments(copy, length);
  pid_t child;
  int error = spawned(list, &child, output[1], errors[1]);
  free(list);
  free(copy);
  close(output[1]);
  close(errors[1]);

  int status = 0;
  if (error == 0) {
    collect(output[0], errors[0], buffers);
    while (waitpid(child, &status, 0) < 0) {
      if (errno != EINTR) {
        abort();
      }
    }
    status = WIFSIGNALED(status) ? 128 + WTERMSIG(status) : WEXITSTATUS(status);
  }
  close(output[0]);
  close(errors[0]);
  unsigned char *made =
      block(error == 0 ? RAN : outcome_of(error), status, buffers);
  free(buffers[0].bytes);
  free(buffers[1].bytes);
  return made;
}

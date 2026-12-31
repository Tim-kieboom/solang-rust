/* The files of `std.fs` for a built program. `files` is the number of the file system: 0 is that of the operating
   system, the only one such a program can have, as the others are those of a test. Paths are UTF-8 and are not
   ended by a 0. */
#include <errno.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static FILE *opened(size_t files, const unsigned char *path, size_t length, const char *mode) {
    if (files != 0) {
        abort();
    }
    char *name = malloc(length + 1);
    if (name == NULL) {
        abort();
    }
    memcpy(name, path, length);
    name[length] = 0;
    FILE *file = fopen(name, mode);
    int error = errno;
    free(name);
    errno = error;
    return file;
}

int solFsWrite(size_t files, const unsigned char *path, size_t length, const unsigned char *text,
               size_t textLength) {
    FILE *file = opened(files, path, length, "wb");
    if (file == NULL) {
        return 1;
    }
    size_t written = fwrite(text, 1, textLength, file);
    int closed = fclose(file);
    return written == textLength && closed == 0 ? 0 : 1;
}

/* 0 for no such file, 1 for one that may not be read, otherwise the number of its bytes and 2. */
size_t solFsLength(size_t files, const unsigned char *path, size_t length) {
    FILE *file = opened(files, path, length, "rb");
    if (file == NULL) {
        return errno == EACCES || errno == EPERM ? 1 : 0;
    }
    long size = fseek(file, 0, SEEK_END) == 0 ? ftell(file) : -1;
    fclose(file);
    return size < 0 ? 1 : (size_t)size + 2;
}

size_t solFsRead(size_t files, const unsigned char *path, size_t length, unsigned char *into,
                 size_t capacity) {
    FILE *file = opened(files, path, length, "rb");
    if (file == NULL) {
        return 0;
    }
    size_t read = fread(into, 1, capacity, file);
    fclose(file);
    return read;
}

//go:build android

package main

/*
#include <stdint.h>
*/
import "C"
import "unsafe"

// None of the C buffers are retained once the corresponding call returns.

//export MSReserve
func MSReserve() C.uint64_t { return C.uint64_t(reserve()) }

//export MSRelease
func MSRelease(id C.uint64_t) { release(uint64(id)) }

//export MSOperate
func MSOperate(id C.uint64_t, input unsafe.Pointer, size C.int, output unsafe.Pointer, capacity C.int) C.int {
	if size < 1 || size > 256<<10 || capacity <= 0 {
		return -1
	}
	b := run(uint64(id), unsafe.Slice((*byte)(input), int(size)))
	if len(b) > int(capacity) {
		return -1
	}
	copy(unsafe.Slice((*byte)(output), int(capacity)), b)
	clear(b)
	return C.int(len(b))
}

//export MSRead
func MSRead(id C.uint64_t, target unsafe.Pointer, size C.int) C.int {
	if size <= 0 || size > 256<<10 {
		return -1
	}
	return C.int(read(uint64(id), unsafe.Slice((*byte)(target), int(size))))
}

//export MSWrite
func MSWrite(id C.uint64_t, source unsafe.Pointer, size C.int) C.int {
	if size < 0 || size > 256<<10 {
		return -1
	}
	return C.int(write(uint64(id), unsafe.Slice((*byte)(source), int(size))))
}

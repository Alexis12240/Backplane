#pragma once
// What rays.rs adds to wgpu-native's C interface. scripts/build-wgpu-rays.sh puts this file among the headers of the library it makes:
// where the compiler finds it, the library has these.
#include <webgpu/webgpu.h>

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct BpRaysImpl* BpRays;
static const WGPUBufferUsage BpRaysVertices = 1 << 10; // how the buffer of corners is made

BpRays bpRaysCreate(WGPUDevice device, WGPUBuffer vertices, uint32_t solid, uint32_t asked);
void bpRaysRelease(BpRays rays);
WGPUBindGroupLayout bpRaysBindGroupLayout(WGPUDevice device, const WGPUBindGroupLayoutDescriptor* descriptor, uint32_t binding);
WGPUBindGroup bpRaysBindGroup(WGPUDevice device, const WGPUBindGroupDescriptor* descriptor, uint32_t binding, BpRays rays);

#ifdef __cplusplus
}
#endif

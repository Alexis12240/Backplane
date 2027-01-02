// What a ray meets first, found by walking the tree of Bvh.cpp. Goes in front of pathtrace.wgsl.
var<private> sought : u32; // how many rays so far, for limits.wgsl
fn meet(best : ptr<function, HitInfo>, orig : vec3<f32>, dir : vec3<f32>, tNear : f32, tFar : f32, hidden : u32, anyHit : bool) {
    sought++;
    let invDir = safeInvDir(dir);
    // Keep the near child in a register. Only push deferred siblings.
    // The SAH builder caps the maximum number of splits at 32.
    var stack : array<u32, 32>;
    var sp = 0u;
    var current = 0u;
    loop {
        let node = bvhNodes[current];
        if (node.count > 0u) {
            let first = node.leftOrFirst;
            let last = first + node.count;
            for (var i = first; i < last; i = i + 1u) {
                let tri = readTriangle(i);
                let h = cross(dir, tri.e2);
                let a = dot(tri.e1, h);
                if (abs(a) < 1e-11) { continue; }
                let f = 1.0 / a;
                let s = orig - tri.v0;
                let u = f * dot(s, h);
                if (u < 0.0 || u > 1.0) { continue; }
                let q = cross(s, tri.e1);
                let v = f * dot(dir, q);
                if (v < 0.0 || u + v > 1.0) { continue; }
                let t = f * dot(tri.e2, q);
                if (t > tNear && t < min((*best).t, tFar)) {
                    if (passes(tri, u, v, hidden, anyHit)) { continue; }
                    (*best).hit = true;
                    if (anyHit) { return; }
                    (*best).t = t;
                    (*best).triIdx = i;
                    (*best).u = u;
                    (*best).v = v;
                    (*best).isFloor = false;
                }
            }
        } else {
            let leftIdx = node.leftOrFirst;
            let rightIdx = leftIdx + 1u;
            let tL = intersectAabb(orig, invDir, bvhNodes[leftIdx].bmin, bvhNodes[leftIdx].bmax, tNear, min((*best).t, tFar));
            let tR = intersectAabb(orig, invDir, bvhNodes[rightIdx].bmin, bvhNodes[rightIdx].bmax, tNear, min((*best).t, tFar));
            if (min(tL, tR) < 1e29) {
                current = select(rightIdx, leftIdx, tL <= tR);
                if (max(tL, tR) < 1e29) {
                    stack[sp] = select(leftIdx, rightIdx, tL <= tR);
                    sp++;
                }
                continue;
            }
        }
        if (sp == 0u) { break; }
        sp--;
        current = stack[sp];
    }
}

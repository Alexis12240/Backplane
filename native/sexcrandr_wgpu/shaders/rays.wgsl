enable wgpu_ray_query;
// What a ray meets first, found by the ray tracing cores of the graphics card. Goes in front of pathtrace.wgsl in place of tree.wgsl.
// The triangles are in two lots (Renderer.cpp, createBvhGpuBuffers): those that stop every ray, then those `passes` has a say in.
@group(0) @binding(21) var bodies : acceleration_structure;

var<private> sought : u32; // how many rays so far, for limits.wgsl
fn meet(best : ptr<function, HitInfo>, orig : vec3<f32>, dir : vec3<f32>, tNear : f32, tFar : f32, hidden : u32, anyHit : bool) {
    sought++;
    let far = min((*best).t, tFar);
    if (far <= tNear) { return; }
    let solid = bvhNodes[0].leftOrFirst; // how many are in the first lot
    // With something hidden every triangle has to be asked about.
    let ask = hidden != 0u || uPt.clipMin.w > 0.5;
    var query : ray_query;
    rayQueryInitialize(&query, bodies, RayDesc(select(0u, 2u, ask) | select(0u, 4u, anyHit), 0xffu, tNear, far, orig, dir));
    while (rayQueryProceed(&query)) {
        let met = rayQueryGetCandidateIntersection(&query);
        if (!passes(readTriangle(met.primitive_index + met.geometry_index * solid), met.barycentrics.x, met.barycentrics.y, hidden, anyHit)) {
            rayQueryConfirmIntersection(&query);
        }
    }
    let met = rayQueryGetCommittedIntersection(&query);
    if (met.kind == RAY_QUERY_INTERSECTION_NONE) { return; }
    (*best).hit = true;
    (*best).t = met.t;
    (*best).triIdx = met.primitive_index + met.geometry_index * solid;
    (*best).u = met.barycentrics.x;
    (*best).v = met.barycentrics.y;
    (*best).isFloor = false;
}

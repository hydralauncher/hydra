// D3D12's newer ways to draw and compute: rays, mesh shaders and tiled resources.

RaytracingAccelerationStructure scene : register(t0);
RWStructuredBuffer<uint> output : register(u0);

static const uint side = 16;

RayDesc ray(uint2 at)
{
    RayDesc r;
    r.Origin = float3((at + 0.5) / side, 0);
    r.Direction = float3(0, 0, 1);
    r.TMin = 0;
    r.TMax = 100;
    return r;
}

// Which instance, how far, and where in the triangle.
uint answer(uint instance, float t, float2 barycentrics) { return instance << 16 | uint(t + 0.5) << 8 | uint(barycentrics.x * side); }

[numthreads(8, 8, 1)]
void cs_query(uint3 id : SV_DispatchThreadID)
{
    RayQuery<RAY_FLAG_NONE> q;
    q.TraceRayInline(scene, RAY_FLAG_NONE, 0xff, ray(id.xy));
    while (q.Proceed())
        if (q.CandidateType() == CANDIDATE_NON_OPAQUE_TRIANGLE)
            q.CommitNonOpaqueTriangleHit();
    output[id.y * side + id.x] = q.CommittedStatus() == COMMITTED_TRIANGLE_HIT
            ? answer(q.CommittedInstanceID(), q.CommittedRayT(), q.CommittedTriangleBarycentrics()) : 0xffffffff;
}

struct found
{
    uint value;
};

[shader("raygeneration")]
void ray_start()
{
    found p = {0};
    TraceRay(scene, RAY_FLAG_NONE, 0xff, 0, 1, 0, ray(DispatchRaysIndex().xy), p);
    output[DispatchRaysIndex().y * side + DispatchRaysIndex().x] = p.value;
}

[shader("closesthit")]
void ray_hit(inout found p, BuiltInTriangleIntersectionAttributes a) { p.value = answer(InstanceID(), RayTCurrent(), a.barycentrics); }

[shader("miss")]
void ray_miss(inout found p) { p.value = 0xffffffff; }

struct corner
{
    float4 position : SV_Position;
    float4 color : COLOR;
};

// The triangle of d3d11.hlsl.
static const float2 places[3] = {float2(-1, 1), float2(1, 1), float2(-1, -1)};
static const float4 colors[3] = {float4(1, 0, 0, 1), float4(0, 1, 0, 1), float4(0, 0, 1, 1)};

corner corner_of(uint i)
{
    corner c = {float4(places[i], 0.5, 1), colors[i]};
    return c;
}

[numthreads(1, 1, 1)]
[outputtopology("triangle")]
void ms_main(out vertices corner v[3], out indices uint3 t[1])
{
    SetMeshOutputCounts(3, 1);
    for (uint i = 0; i < 3; ++i)
        v[i] = corner_of(i);
    t[0] = uint3(0, 1, 2);
}

struct parcel
{
    uint drawing;
};
groupshared parcel sent;

// Three groups, of which one draws.
[numthreads(1, 1, 1)]
void as_main()
{
    sent.drawing = 2;
    DispatchMesh(3, 1, 1, sent);
}

[numthreads(1, 1, 1)]
[outputtopology("triangle")]
void ms_sent(uint group : SV_GroupID, in payload parcel got, out vertices corner v[3], out indices uint3 t[1])
{
    bool drawing = group == got.drawing;
    SetMeshOutputCounts(drawing ? 3 : 0, drawing ? 1 : 0);
    if (!drawing)
        return;
    for (uint i = 0; i < 3; ++i)
        v[i] = corner_of(i);
    t[0] = uint3(0, 1, 2);
}

float4 ps_main(corner i) : SV_Target { return i.color; }

Texture2D<uint> tiles : register(t0);

// One texel of each of the four tiles, and whether there is memory behind it.
[numthreads(4, 1, 1)]
void cs_tiles(uint3 id : SV_DispatchThreadID)
{
    uint status;
    output[id.x] = tiles.Load(int3(id.x % 2 * 128 + 5, id.x / 2 * 128 + 9, 0), int2(0, 0), status);
    output[id.x + 4] = CheckAccessFullyMapped(status);
}

#include <metal_stdlib>
using namespace metal;
kernel void light(device const uchar4* src [[buffer(0)]],device uchar4* out [[buffer(1)]],constant uint* a [[buffer(2)]],uint2 p [[thread_position_in_grid]]){
 uint w=a[0],h=a[1];
 if(p.x>=w||p.y>=h)return;
 uint i=p.y*w+p.x;
 float3 c=float3(src[i].xyz);
 float3 sun=float3(src[i-(p.y>0?w:0)-(p.x>0?1:0)].xyz);
 float3 shade=float3(src[i+(p.y+1<h?w:0)+(p.x+1<w?1:0)].xyz);
 float edge=clamp(dot(shade-sun,float3(.07,.14,.08)),-18.f,22.f);
 float z=float(p.y)/h;
 c=c*(1.f-.18f*smoothstep(.70f,1.f,z))+edge;
 if(src[i].x==187&&src[i].y==138&&src[i].z==36){
   c+=float3(18,16,5)*sin(float(p.x)*.084f+float(p.y)*1.71f+float(a[2])*.06f);
 }
 // Material channel carries heat or smoke coverage.
 float glow=0.;
 for(int r=2;r<=14;r+=4){
   uint4 ids=uint4(i-min(p.x,uint(r)),i+min(w-1-p.x,uint(r)),i-w*min(p.y,uint(r)),i+w*min(h-1-p.y,uint(r)));
   for(int k=0;k<4;k++){uint heat=src[ids[k]].w;if(heat>0&&heat<128)glow+=float(heat)*.11f*(1.f-float(r)/17.f);}
 }
 c+=float3(.08f,.52f,1.f)*glow;
 if(src[i].w==128)c+=float3(6,5,4)*sin(float(p.x+p.y)*.18f+float(a[2])*.1f);
 out[i]=uchar4(uchar3(clamp(c,0.f,255.f)),0);
}

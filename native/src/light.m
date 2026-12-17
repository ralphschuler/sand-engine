#import <Metal/Metal.h>
#import <Foundation/Foundation.h>

@interface SandLight : NSObject
@property(strong) id<MTLCommandQueue> queue;
@property(strong) id<MTLComputePipelineState> pipeline;
@property(strong) id<MTLBuffer> input;
@property(strong) id<MTLBuffer> output;
@end
@implementation SandLight
@end
void *light_create(const char *source, unsigned bytes) {
 @autoreleasepool {
 id<MTLDevice> d=MTLCreateSystemDefaultDevice();
 if(!d)return NULL;
 NSError *error=nil;
 id<MTLLibrary> lib=[d newLibraryWithSource:[NSString stringWithUTF8String:source] options:nil error:&error];
 if(!lib){NSLog(@"Shader %@",error);return NULL;}
 SandLight *s=[SandLight new];
 s.pipeline=[d newComputePipelineStateWithFunction:[lib newFunctionWithName:@"light"] error:&error];
 s.queue=[d newCommandQueue];
 s.input=[d newBufferWithLength:bytes options:MTLResourceStorageModeShared];
 s.output=[d newBufferWithLength:bytes options:MTLResourceStorageModeShared];
 if(!s.pipeline||!s.queue||!s.input||!s.output)return NULL;
 fprintf(stderr,"Metal %s\n",d.name.UTF8String);
 return (__bridge_retained void *)s;
 }
}
void light_free(void *p){CFRelease(p);}
double light_run(void *p,void *pixels,unsigned width,unsigned height,unsigned tick){
 @autoreleasepool {
 SandLight *s=(__bridge SandLight*)p;
 size_t bytes=(size_t)width*height*4;
 if(bytes!=s.input.length)return -1;
 memcpy(s.input.contents,pixels,bytes);
 id<MTLCommandBuffer> b=[s.queue commandBuffer];
 id<MTLComputeCommandEncoder> e=[b computeCommandEncoder];
 if(!e)return -1;
 [e setComputePipelineState:s.pipeline];
 [e setBuffer:s.input offset:0 atIndex:0];[e setBuffer:s.output offset:0 atIndex:1];
 unsigned args[]={width,height,tick};
 [e setBytes:args length:sizeof(args) atIndex:2];
 [e dispatchThreadgroups:MTLSizeMake((width+15)/16,(height+7)/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
 [e endEncoding];[b commit];[b waitUntilCompleted];
 if(b.status!=MTLCommandBufferStatusCompleted)return -1;
 memcpy(pixels,s.output.contents,bytes);
 return (b.GPUEndTime-b.GPUStartTime)*1000.0;
 }
}

#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform sampler2D scene;
uniform vec2 pixel;
uniform float time;
float heat(vec2 p){
 float h=texture2D(scene,p).a;
 return h<0.5?h:0.0;
}
void main(){
 vec2 uv=gl_FragCoord.xy*pixel;
 vec4 raw=texture2D(scene,uv);
 vec3 c=raw.bgr;
 vec3 a=texture2D(scene,uv-pixel).bgr;
 vec3 b=texture2D(scene,uv+pixel).bgr;
 float edge=clamp(dot(b-a,vec3(.08,.14,.07)),-.07,.086);
 c=c*(1.0-.18*smoothstep(.70,1.0,uv.y))+edge;
 float glow=0.0;
 for(int k=1;k<=2;k++){
   vec2 r=pixel*(float(k)*4.0);
   glow+=heat(uv+vec2(r.x,0))+heat(uv-vec2(r.x,0))+heat(uv+vec2(0,r.y))+heat(uv-vec2(0,r.y));
 }
 c+=glow*vec3(.11,.055,.009);
 if(raw.a>.5)c+=vec3(.016,.020,.024)*sin(dot(gl_FragCoord.xy,vec2(.18))+time);
 gl_FragColor=vec4(c.bgr,1.0);
}

//! Draws the scenes with shaders: what never changes once, what moves at a lower resolution,
//! a pass that puts the two together, and a plain copy of that to the screen. A small
//! graphics chip can then work on far fewer pixels than the TV has.
use crate::ambient::Scene;
use eframe::egui::{self, Rect};
use eframe::egui_glow::{self, glow, ShaderVersion};
use glow::HasContext;
use std::sync::{Arc, Mutex};

const COMMON: &str = include_str!("shaders/common.glsl");
const SCENES: [&str; 3] = [
    include_str!("shaders/fire.glsl"),
    include_str!("shaders/rain.glsl"),
    include_str!("shaders/water.glsl"),
];
const VERTEX: &str = "ATTRIBUTE vec2 a_pos;
VARYING vec2 v_uv;
void main() {
    v_uv = a_pos * 0.5 + 0.5;
    gl_Position = vec4(a_pos, 0.0, 1.0);
}";
const MAIN: &str = "
void main() {
    vec2 p = vec2((v_uv.x - 0.5) * u_aspect, v_uv.y);
#if PASS == 0
    OUT = still(p);
#elif PASS == 1
    OUT = moving(p);
#elif PASS == 2
    vec3 c = combine(p, TEXTURE(u_still, v_uv).rgb, TEXTURE(u_moving, v_uv));
    // A grain of noise keeps dark gradients from banding.
    c += (TEXTURE(u_noise, gl_FragCoord.xy / 256.0).g - 0.5) / 160.0;
    OUT = vec4(c, 1.0);
#else
    OUT = vec4(TEXTURE(u_still, v_uv).rgb * u_fade, u_fade);
#endif
}";

/// Built on first use, on the thread that draws.
#[derive(Default)]
pub struct Gpu(Mutex<Option<Result<State, String>>>);

struct Program {
    id: glow::Program,
    time: Option<glow::UniformLocation>,
    aspect: Option<glow::UniformLocation>,
    fade: Option<glow::UniformLocation>,
    sparks: Option<glow::UniformLocation>,
}

#[derive(Clone, Copy)]
struct Target {
    texture: glow::Texture,
    size: [i32; 2],
}

struct State {
    version: ShaderVersion,
    quad: glow::Buffer,
    array: Option<glow::VertexArray>,
    frame: glow::Framebuffer,
    noise: glow::Texture,
    still: Target,
    moving: Target,
    composed: Target,
    /// Frames drawn since the moment, to say how fast it goes.
    drawn: (u32, std::time::Instant),
    programs: [Option<[Program; 4]>; 3],
    broken: [bool; 3],
    /// The scene and size the still picture was painted for.
    painted: Option<(usize, [i32; 2])>,
}

#[derive(Clone, Copy)]
pub struct Shot {
    pub scene: Scene,
    pub time: f32,
    pub fade: f32,
    /// Height the moving parts are drawn at; less is cheaper and softer.
    pub detail: i32,
    /// Height the whole picture is put together at, before it fills the screen.
    pub size: i32,
}

/// Where each spark is and how bright: x, y, strength.
fn sparks(time: f32) -> [f32; 22 * 3] {
    let mut out = [0.0; 22 * 3];
    for (i, spark) in out.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let random = |k: f32| ((i as f32 * 12.9898 + k * 78.233).sin() * 43758.547).rem_euclid(1.0);
        let life = (time * (0.16 + 0.35 * random(1.0)) + random(2.0)).fract();
        let sway = (time * 0.9 + i as f32 * 3.0).sin() * 0.06 * life;
        *spark = [
            (random(3.0) - 0.5) * 0.4 + sway,
            0.28 + life * (0.25 + 0.3 * random(4.0)),
            1.0 - life,
        ];
    }
    out
}

/// Whether a scene could not be built here; it is not tried again.
pub fn broken(gpu: &Gpu, scene: Scene) -> bool {
    // Never waits: the drawing thread holds this while it works.
    gpu.0.try_lock().is_ok_and(|state| match &*state {
        Some(Ok(state)) => state.broken[scene as usize],
        Some(Err(_)) => true,
        None => false,
    })
}

/// The shape that paints one frame over `rect`.
pub fn paint(gpu: Arc<Gpu>, rect: Rect, shot: Shot) -> egui::Shape {
    let call = egui_glow::CallbackFn::new(move |info, painter| {
        let mut state = gpu.0.lock().unwrap_or_else(|e| e.into_inner());
        let gl = painter.gl();
        // SAFETY: called by egui on its GL thread with its context current; everything
        // bound here is put back or set again by egui afterwards.
        let state = state.get_or_insert_with(|| unsafe {
            State::new(gl).inspect_err(|error| eprintln!("Scenes cannot be drawn: {error}"))
        });
        if let Ok(state) = state {
            let area = info.viewport_in_pixels();
            let screen = painter.intermediate_fbo();
            let view = [
                area.left_px,
                area.from_bottom_px,
                area.width_px,
                area.height_px,
            ];
            // SAFETY: as above.
            if let Err(error) = unsafe { state.draw(gl, screen, view, shot) } {
                eprintln!("Scene failed: {error}");
            }
        }
    });
    egui::Shape::Callback(egui::PaintCallback {
        rect,
        callback: Arc::new(call),
    })
}

unsafe fn texture(gl: &glow::Context, wrap: u32) -> Result<glow::Texture, String> {
    let texture = gl.create_texture()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
    for (name, value) in [
        (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
        (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
        (glow::TEXTURE_WRAP_S, wrap),
        (glow::TEXTURE_WRAP_T, wrap),
    ] {
        gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
    }
    Ok(texture)
}

unsafe fn fill(gl: &glow::Context, texture: glow::Texture, size: [i32; 2], data: Option<&[u8]>) {
    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
    gl.tex_image_2d(
        glow::TEXTURE_2D,
        0,
        glow::RGBA as i32,
        size[0],
        size[1],
        0,
        glow::RGBA,
        glow::UNSIGNED_BYTE,
        glow::PixelUnpackData::Slice(data),
    );
}

unsafe fn compile(
    gl: &glow::Context,
    version: ShaderVersion,
    scene: &str,
    pass: usize,
) -> Result<Program, String> {
    let new = version.is_new_shader_interface();
    let head = |varying: &str| {
        let (attribute, varying, sample) = if new {
            ("in", varying, "texture")
        } else {
            ("attribute", "varying", "texture2D")
        };
        format!(
            "{}\n#define ATTRIBUTE {attribute}\n#define VARYING {varying}\n#define TEXTURE {sample}\n",
            version.version_declaration()
        )
    };
    let out = if new {
        "out vec4 OUT;\n"
    } else {
        "#define OUT gl_FragColor\n"
    };
    let vertex = head("out") + VERTEX;
    let fragment = head("in") + &format!("#define PASS {pass}\n{COMMON}\n{out}{scene}\n{MAIN}\n");

    let program = gl.create_program()?;
    let mut shaders = Vec::new();
    for (kind, source) in [
        (glow::VERTEX_SHADER, vertex),
        (glow::FRAGMENT_SHADER, fragment),
    ] {
        let shader = gl.create_shader(kind)?;
        gl.shader_source(shader, &source);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            let log = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            for shader in shaders {
                gl.delete_shader(shader);
            }
            gl.delete_program(program);
            return Err(log);
        }
        gl.attach_shader(program, shader);
        shaders.push(shader);
    }
    gl.bind_attrib_location(program, 0, "a_pos");
    gl.link_program(program);
    for shader in shaders {
        gl.delete_shader(shader);
    }
    if !gl.get_program_link_status(program) {
        let log = gl.get_program_info_log(program);
        gl.delete_program(program);
        return Err(log);
    }
    gl.use_program(Some(program));
    for (name, unit) in [("u_noise", 0), ("u_still", 1), ("u_moving", 2)] {
        gl.uniform_1_i32(gl.get_uniform_location(program, name).as_ref(), unit);
    }
    Ok(Program {
        id: program,
        time: gl.get_uniform_location(program, "u_time"),
        aspect: gl.get_uniform_location(program, "u_aspect"),
        fade: gl.get_uniform_location(program, "u_fade"),
        sparks: gl.get_uniform_location(program, "u_sparks"),
    })
}

impl State {
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        let quad = gl.create_buffer()?;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(quad));
        let corners: [f32; 12] = [-1., -1., 1., -1., 1., 1., -1., -1., 1., 1., -1., 1.];
        let bytes: Vec<u8> = corners.iter().flat_map(|v| v.to_ne_bytes()).collect();
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes, glow::STATIC_DRAW);

        let noise = texture(gl, glow::REPEAT)?;
        let mut seed = 0x2545_F491_u32;
        let random: Vec<u8> = (0..256 * 256 * 4)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed >> 11) as u8
            })
            .collect();
        fill(gl, noise, [256, 256], Some(&random));

        let empty = || -> Result<Target, String> {
            Ok(Target {
                texture: texture(gl, glow::CLAMP_TO_EDGE)?,
                size: [0, 0],
            })
        };
        Ok(State {
            version: ShaderVersion::get(gl),
            quad,
            array: gl.create_vertex_array().ok(),
            frame: gl.create_framebuffer()?,
            noise,
            still: empty()?,
            moving: empty()?,
            composed: empty()?,
            drawn: (0, std::time::Instant::now()),
            programs: [None, None, None],
            broken: [false; 3],
            painted: None,
        })
    }

    unsafe fn draw(
        &mut self,
        gl: &glow::Context,
        screen: Option<glow::Framebuffer>,
        view: [i32; 4],
        shot: Shot,
    ) -> Result<(), String> {
        let [left, bottom, width, height] = view;
        if width <= 0 || height <= 0 {
            return Ok(());
        }
        let index = shot.scene as usize;
        if self.broken[index] {
            return Ok(());
        }
        if self.programs[index].is_none() {
            let build = |pass| compile(gl, self.version, SCENES[index], pass);
            match (|| Ok::<_, String>([build(0)?, build(1)?, build(2)?, build(3)?]))() {
                Ok(programs) => self.programs[index] = Some(programs),
                Err(error) => {
                    self.broken[index] = true;
                    return Err(error);
                }
            }
        }
        let at = |rows: i32| [width * rows.min(height) / height, rows.min(height)];
        let sizes = [at(shot.size), at(shot.detail), at(shot.size)];
        let targets = [&mut self.still, &mut self.moving, &mut self.composed];
        for (target, size) in targets.into_iter().zip(sizes) {
            if target.size != size {
                fill(gl, target.texture, size, None);
                target.size = size;
                self.painted = None;
            }
        }
        let Some(programs) = &self.programs[index] else {
            return Ok(());
        };

        gl.bind_vertex_array(self.array);
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.quad));
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.noise));
        for unit in [glow::TEXTURE1, glow::TEXTURE2] {
            gl.active_texture(unit);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }

        let aspect = width as f32 / height as f32;
        let sparks = sparks(shot.time);
        let run = |program: &Program| {
            gl.use_program(Some(program.id));
            gl.uniform_3_f32_slice(program.sparks.as_ref(), &sparks);
            gl.uniform_1_f32(program.time.as_ref(), shot.time);
            gl.uniform_1_f32(program.aspect.as_ref(), aspect);
            gl.uniform_1_f32(program.fade.as_ref(), shot.fade);
            gl.draw_arrays(glow::TRIANGLES, 0, 6);
        };

        gl.disable(glow::SCISSOR_TEST);
        gl.disable(glow::BLEND);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.frame));
        let into = |target: Target| {
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(target.texture),
                0,
            );
            gl.viewport(0, 0, target.size[0], target.size[1]);
        };
        if self.painted != Some((index, sizes[0])) {
            into(self.still);
            run(&programs[0]);
            self.painted = Some((index, sizes[0]));
        }
        gl.active_texture(glow::TEXTURE1);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.still.texture));
        into(self.moving);
        run(&programs[1]);

        gl.active_texture(glow::TEXTURE2);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.moving.texture));
        into(self.composed);
        run(&programs[2]);

        gl.bind_framebuffer(glow::FRAMEBUFFER, screen);
        gl.viewport(left, bottom, width, height);
        gl.enable(glow::SCISSOR_TEST);
        gl.enable(glow::BLEND);
        gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
        gl.active_texture(glow::TEXTURE1);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.composed.texture));
        run(&programs[3]);
        gl.active_texture(glow::TEXTURE0);

        // Into the log, so that a slow machine can be told from a fast one.
        self.drawn.0 += 1;
        let spent = self.drawn.1.elapsed().as_secs_f32();
        if spent > 5.0 {
            // After a pause the count says nothing.
            if spent < 7.0 {
                eprintln!(
                    "Scene {}: {:.0} frames a second",
                    shot.scene.name(),
                    self.drawn.0 as f32 / spent
                );
            }
            self.drawn = (0, std::time::Instant::now());
        }
        Ok(())
    }
}

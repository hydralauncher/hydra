# Draws a red unshaded cube on blue, then checks the frame the GPU made.
extends Node3D

var frames := 0
var start := Time.get_ticks_msec()

func _ready() -> void:
	var camera := Camera3D.new()
	camera.position = Vector3(0, 0, 3)
	add_child(camera)
	var env := WorldEnvironment.new()
	env.environment = Environment.new()
	env.environment.background_mode = Environment.BG_COLOR
	env.environment.background_color = Color(0, 0, 1)
	add_child(env)
	var cube := MeshInstance3D.new()
	cube.mesh = BoxMesh.new()
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.albedo_color = Color(1, 0, 0)
	cube.material_override = material
	add_child(cube)

func _process(_delta: float) -> void:
	frames += 1
	if frames < 240:
		return
	set_process(false)
	await RenderingServer.frame_post_draw
	var image := get_viewport().get_texture().get_image()
	var middle := image.get_pixel(image.get_width() / 2, image.get_height() / 2)
	var corner := image.get_pixel(2, 2)
	var ok := middle.r > 0.9 and middle.b < 0.1 and corner.b > 0.9 and corner.r < 0.1
	var device := RenderingServer.get_rendering_device()
	print("device: ", device.get_device_name() if device else "none", ", ", OS.get_name(), " ", Engine.get_architecture_name())
	print("frames: ", frames, " in ", Time.get_ticks_msec() - start, " ms, middle ", middle, ", corner ", corner)
	print("result: ", "PASSED" if ok and device else "FAILED")
	get_tree().quit(0 if ok and device else 1)

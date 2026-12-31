use jni::JNIEnv;
use jni::objects::JObject;
use std::sync::Once;

static ONCE: Once = Once::new();

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_life_panel_data_Network_lend(
    env: JNIEnv,
    _network: JObject,
    context: JObject,
) {
    let (Ok(machine), Ok(context)) = (env.get_java_vm(), env.new_global_ref(context)) else { return };
    ONCE.call_once(|| {
        let context = std::mem::ManuallyDrop::new(context);
        unsafe {
            iroh::dns::install_android_jni_context(
                machine.get_java_vm_pointer().cast(),
                context.as_obj().as_raw().cast(),
            );
        }
    });
}

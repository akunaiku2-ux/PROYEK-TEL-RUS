# The generated UniFFI bindings reach native code through JNA, which looks up library
# interfaces, structures and callbacks by reflection.
-keep class com.sun.jna.** { *; }
-keep class uniffi.drive_ffi.** extends com.sun.jna.** { *; }
-keep interface uniffi.drive_ffi.** { *; }
-keep class uniffi.drive_ffi.UniffiLib { *; }
-keep class uniffi.drive_ffi.IntegrityCheckingUniffiLib { *; }
# Desktop windowing classes that JNA refers to and Android does not have.
-dontwarn java.awt.**

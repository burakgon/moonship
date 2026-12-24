# libmoonship_terminal and libmoonship_drawing export name-based JNI entry points.
-keep,allowoptimization class com.bgnresearch.moonship.terminal.NativeTerminal {
    native <methods>;
}
-keep,allowoptimization class com.bgnresearch.moonship.terminal.Draw {
    native <methods>;
}

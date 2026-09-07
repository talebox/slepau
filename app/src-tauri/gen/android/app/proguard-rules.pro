# Add project specific ProGuard rules here.
# You can control the set of applied configuration files using the
# proguardFiles setting in build.gradle.
#
# For more details, see
#   http://developer.android.com/guide/developing/tools/proguard.html

# If your project uses WebView with JS, uncomment the following
# and specify the fully qualified class name to the JavaScript interface
# class:
#-keepclassmembers class fqcn.of.javascript.interface.for.webview {
#   public *;
#}

# Uncomment this to preserve the line number information for
# debugging stack traces.
#-keepattributes SourceFile,LineNumberTable

# If you keep the line number information, uncomment this to
# hide the original source file name.
#-renamesourcefileattribute SourceFile

# The JNI door (`Wake.kt` <-> `wake::android`). A renamed class or method is
# a symbol the .so doesn't export, and it fails at the first push and
# nowhere else — which is invisible until a real phone. AGP's default file
# already keeps native members; this says so out loud, at the one place
# where getting it wrong costs a whole feature.
-keepclasseswithmembernames,includedescriptorclasses class dev.talebox.app.Wake {
    native <methods>;
}
# Included into whisper.cpp's CMake projects through CMAKE_PROJECT_INCLUDE
# (.cargo/config.toml). Under the Visual Studio generator cmake-rs replaces
# CMAKE_<LANG>_FLAGS_RELEASE with cc's flags and drops every /O flag, which
# left whisper.cpp and ggml at MSVC's default /Od: unoptimized, tens of times
# slower on CPU and slow on GPU too, since decoding runs on the CPU.
if(MSVC)
  string(APPEND CMAKE_C_FLAGS_RELEASE " /O2 /Ob2 /DNDEBUG")
  string(APPEND CMAKE_CXX_FLAGS_RELEASE " /O2 /Ob2 /DNDEBUG")
endif()

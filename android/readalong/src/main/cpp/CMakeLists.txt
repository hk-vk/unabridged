cmake_minimum_required(VERSION 3.22)
project(readalong LANGUAGES C CXX)

include(ExternalProject)
include(FetchContent)

FetchContent_Declare(transcribe
    URL https://codeload.github.com/anomalyco/transcribe.cpp/tar.gz/60bed89dab84f7c1fddc3a17ad7fa8a27ddfba19
    URL_HASH SHA256=45dbe23f9d061ba9182ff93770c61fa608cd53c8f3b6503c4efca1c9fd1045f6)
FetchContent_GetProperties(transcribe)
if(NOT transcribe_POPULATED)
    FetchContent_Populate(transcribe)
endif()

# Builds the JNI library for one level of the processor's instructions. Each has its own copy of the engine, because
# ggml picks its kernels when it is compiled.
function(add_engine name arch)
    set(flags "-fvisibility=hidden -ffunction-sections -fdata-sections ${ARGN}")
    ExternalProject_Add(${name}-engine
        SOURCE_DIR ${transcribe_SOURCE_DIR}
        CMAKE_ARGS -DCMAKE_TOOLCHAIN_FILE=${CMAKE_TOOLCHAIN_FILE} -DCMAKE_MAKE_PROGRAM=${CMAKE_MAKE_PROGRAM}
            -DANDROID_ABI=${ANDROID_ABI} -DANDROID_PLATFORM=${ANDROID_PLATFORM} -DANDROID_STL=${ANDROID_STL}
            -DCMAKE_BUILD_TYPE=Release -DCMAKE_POSITION_INDEPENDENT_CODE=ON
            -DCMAKE_C_FLAGS=${flags} -DCMAKE_CXX_FLAGS=${flags}
            -DTRANSCRIBE_BUILD_TESTS=OFF -DTRANSCRIBE_BUILD_EXAMPLES=OFF -DTRANSCRIBE_BUILD_TOOLS=OFF
            -DTRANSCRIBE_USE_SYSTEM_BLAS=OFF -DTRANSCRIBE_INSTALL=OFF
            -DGGML_NATIVE=OFF -DGGML_CPU_ARM_ARCH=${arch}
        # A few jobs, one engine at a time: this is a lot of C++ for a small computer.
        BUILD_COMMAND ${CMAKE_COMMAND} --build <BINARY_DIR> --target transcribe -j 4
        USES_TERMINAL_BUILD ON
        INSTALL_COMMAND ""
        BUILD_BYPRODUCTS <BINARY_DIR>/src/libtranscribe.a <BINARY_DIR>/ggml/src/libggml.a
            <BINARY_DIR>/ggml/src/libggml-cpu.a <BINARY_DIR>/ggml/src/libggml-base.a)
    ExternalProject_Get_Property(${name}-engine BINARY_DIR)

    add_library(${name} SHARED transcriber.cpp)
    add_dependencies(${name} ${name}-engine)
    target_compile_features(${name} PRIVATE cxx_std_17)
    target_include_directories(${name} PRIVATE ${transcribe_SOURCE_DIR}/include)
    target_link_libraries(${name} PRIVATE -Wl,--start-group ${BINARY_DIR}/src/libtranscribe.a
        ${BINARY_DIR}/ggml/src/libggml.a ${BINARY_DIR}/ggml/src/libggml-cpu.a ${BINARY_DIR}/ggml/src/libggml-base.a
        -Wl,--end-group)
    # The app can only strip libraries when it has the NDK too. Unstripped, each takes 44 MB instead of 3.
    target_link_options(${name} PRIVATE -Wl,--gc-sections -Wl,--exclude-libs,ALL -Wl,--strip-all)
endfunction()

if(ANDROID_ABI STREQUAL "armeabi-v7a")
    add_engine(readalong armv7-a -mfpu=neon-vfpv4)
else()
    add_engine(readalong armv8-a)
    add_engine(readalong-dotprod armv8.2-a+fp16+dotprod)
endif()

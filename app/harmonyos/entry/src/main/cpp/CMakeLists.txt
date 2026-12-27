cmake_minimum_required(VERSION 3.13)
project(ub_napi)
set(CMAKE_CXX_STANDARD 17)
set(NATIVERENDER_ROOT_PATH ${CMAKE_CURRENT_SOURCE_DIR})
# ub_core.h 与预编译 libub_core.so 由 build_harmonyos.sh 拷入
include_directories(${NATIVERENDER_ROOT_PATH}/include)
add_library(ub_napi SHARED napi_init.cpp)
find_library(hilog-lib hilog_ndk.z)
target_link_libraries(ub_napi PUBLIC
    ${NATIVERENDER_ROOT_PATH}/../../../libs/${OHOS_ARCH}/libub_core.so
    libace_napi.z.so ${hilog-lib})
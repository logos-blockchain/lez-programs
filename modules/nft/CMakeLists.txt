cmake_minimum_required(VERSION 3.14)
project(NftModulePlugin LANGUAGES CXX)

if(DEFINED ENV{LOGOS_MODULE_BUILDER_ROOT})
    include($ENV{LOGOS_MODULE_BUILDER_ROOT}/cmake/LogosModule.cmake)
elseif(EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/cmake/LogosModule.cmake")
    include(cmake/LogosModule.cmake)
else()
    message(FATAL_ERROR "LogosModule.cmake not found. Set LOGOS_MODULE_BUILDER_ROOT.")
endif()

file(READ "${CMAKE_CURRENT_SOURCE_DIR}/metadata.json" METADATA_JSON)
string(JSON MODULE_NAME GET ${METADATA_JSON} name)

logos_module(
    NAME ${MODULE_NAME}
    SOURCES
        src/nft_module_impl.h
        src/nft_module_impl.cpp
        src/nft_account_read.h
        src/nft_account_read.cpp
        src/nft_program_binary.h
        src/nft_program_binary.cpp
        src/nft_transaction.h
        src/nft_transaction.cpp
    EXTERNAL_LIBS
        nft_ffi
)

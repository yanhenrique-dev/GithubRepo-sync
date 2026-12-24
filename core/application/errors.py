"""Erros de domínio. A camada HTTP traduz `status` + mensagem para HTTPException.

A aplicação não importa FastAPI: um script, a bandeja ou um teste pode chamar
os casos de uso e receber exceções com significado, não códigos HTTP.
"""
from __future__ import annotations


class DomainError(Exception):
    status = 400


class ScanInvalid(DomainError):
    status = 400


class CheckLimitExceeded(DomainError):
    status = 400


class UnmappedRepo(DomainError):
    status = 400


class RemoteTimeout(DomainError):
    status = 504


class RemoteBranchMissing(DomainError):
    status = 502


class RemoteFailed(DomainError):
    status = 502


class UpdateFailed(DomainError):
    status = 502


class RateLimitedError(DomainError, RuntimeError):
    """429 do GitHub: retry_after em segundos (header do upstream ou default)."""

    status = 429

    def __init__(self, message: str, retry_after: int = 60) -> None:
        super().__init__(message)
        self.retry_after = max(0, int(retry_after))


class InvalidTokenError(DomainError, RuntimeError):
    """401 do GitHub: o token configurado é inválido."""

    status = 401

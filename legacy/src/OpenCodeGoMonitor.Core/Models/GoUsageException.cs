namespace OpenCodeGoMonitor.Core.Models;

public enum GoUsageErrorKind
{
    Configuration,
    InvalidKey,
    Permission,
    NotSubscribed,
    RateLimited,
    Network,
    Server,
    Protocol
}

public sealed class GoUsageException : Exception
{
    public GoUsageException(string message, GoUsageErrorKind kind, int? statusCode = null, Exception? innerException = null)
        : base(message, innerException)
    {
        Kind = kind;
        StatusCode = statusCode;
    }

    public GoUsageErrorKind Kind { get; }

    public int? StatusCode { get; }
}

